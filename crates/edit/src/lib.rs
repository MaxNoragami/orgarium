//! Editing a document: caret, selection, typing, structure and undo.
//!
//! Positions address the editable text of a block (heading title,
//! paragraph, list item, footnote) by byte offset. Other blocks are skipped
//! by the caret. Every edited block drops its remembered source so it is
//! written in canonical Org; untouched blocks stay byte-identical.
mod clip;
mod code;
mod edit;
mod fences;
mod history;
mod links;
mod live;
mod meta;
pub mod nav;
mod raw;
pub mod read_date;
pub mod rich;
mod runs;
mod source;
mod structure;

pub use history::Group;
use history::History;
pub use links::{LinkKind, LinkSpan};
use org_model::{Block, BlockKind, Document, MarkKind, Paragraph, Rich};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pos {
    pub block: usize,
    pub offset: usize,
}

impl Pos {
    pub fn new(block: usize, offset: usize) -> Self {
        Self { block, offset }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Pos,
    pub head: Pos,
}

impl Selection {
    pub fn caret(p: Pos) -> Self {
        Self { anchor: p, head: p }
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    pub fn start(&self) -> Pos {
        self.anchor.min(self.head)
    }

    pub fn end(&self) -> Pos {
        self.anchor.max(self.head)
    }

    /// Part of the selection inside block `i` with text length `len`.
    pub fn range_in(&self, i: usize, len: usize) -> Option<std::ops::Range<usize>> {
        let (s, e) = (self.start(), self.end());
        if i < s.block || i > e.block || self.is_empty() {
            return None;
        }
        let a = if i == s.block { s.offset } else { 0 };
        let b = if i == e.block { e.offset } else { len };
        Some(a..b)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Back,
    Forward,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Grapheme,
    Word,
    /// Start or end of the block's text.
    Block,
    Document,
}

pub fn text(b: &Block) -> Option<&Rich> {
    match &b.kind {
        BlockKind::Heading(h) => Some(&h.title),
        BlockKind::Paragraph(p) => Some(&p.text),
        BlockKind::ListItem(i) => Some(&i.text),
        BlockKind::Footnote(f) => Some(&f.text),
        BlockKind::Title(t) => Some(&t.text),
        BlockKind::Verbatim(v) => Some(&v.body),
        BlockKind::Keyword(k) => Some(&k.value),
        _ => None,
    }
}

pub fn text_mut(b: &mut Block) -> Option<&mut Rich> {
    match &mut b.kind {
        BlockKind::Heading(h) => Some(&mut h.title),
        BlockKind::Paragraph(p) => Some(&mut p.text),
        BlockKind::ListItem(i) => Some(&mut i.text),
        BlockKind::Footnote(f) => Some(&mut f.text),
        BlockKind::Title(t) => Some(&mut t.text),
        BlockKind::Verbatim(v) => Some(&mut v.body),
        BlockKind::Keyword(k) => Some(&mut k.value),
        _ => None,
    }
}

pub fn empty_paragraph(indent: &str) -> Block {
    Block::new(BlockKind::Paragraph(Paragraph {
        indent: indent.into(),
        text: Rich::default(),
    }))
}

pub struct Editor {
    pub doc: Document,
    pub sel: Selection,
    /// Marks for the next typed text, set by toggles and deletions.
    stored: Option<Vec<MarkKind>>,
    history: History,
    /// Bumped on every document change.
    pub version: u64,
    /// Nesting of edit operations; only the outermost records history.
    depth: usize,
    /// Heading line shown as Org source while the caret is in it.
    raw: Option<usize>,
    /// The open line is a whole block shown as its Org text (a table, a
    /// drawer, a settings line), not a heading's prefix.
    raw_block: bool,
    /// … and Enter in it starts a new line (a table, a drawer).
    raw_lines: bool,
    /// The heading line as opened and the heading it came from, put back if the line is left unchanged.
    opened: Option<(Rich, Block)>,
}

impl Editor {
    pub fn new(mut doc: Document) -> Self {
        if !doc.blocks.iter().any(|b| text(b).is_some()) {
            doc.blocks.push(empty_paragraph(""));
        }
        let first = doc
            .blocks
            .iter()
            .position(|b| text(b).is_some())
            .unwrap_or(0);
        Self {
            doc,
            sel: Selection::caret(Pos::new(first, 0)),
            stored: None,
            history: History::default(),
            version: 0,
            depth: 0,
            raw: None,
            raw_block: false,
            raw_lines: false,
            opened: None,
        }
    }

    pub fn editable(&self, i: usize) -> bool {
        self.doc.blocks.get(i).and_then(text).is_some()
    }

    pub fn rich(&self, i: usize) -> &Rich {
        text(&self.doc.blocks[i]).expect("editable block")
    }

    /// Text of block `i` for editing; marks the block as edited.
    pub(crate) fn rich_mut(&mut self, i: usize) -> &mut Rich {
        let block = &mut self.doc.blocks[i];
        block.source = None;
        text_mut(block).expect("editable block")
    }

    pub fn len(&self, i: usize) -> usize {
        self.doc
            .blocks
            .get(i)
            .and_then(text)
            .map_or(0, |r| r.text.len())
    }

    pub fn next_editable(&self, after: usize) -> Option<usize> {
        (after + 1..self.doc.blocks.len()).find(|&i| self.editable(i))
    }

    pub fn prev_editable(&self, before: usize) -> Option<usize> {
        (0..before.min(self.doc.blocks.len()))
            .rev()
            .find(|&i| self.editable(i))
    }

    /// Nearest valid position.
    pub fn clamp(&self, p: Pos) -> Pos {
        let block = if self.editable(p.block) {
            p.block
        } else {
            match self
                .next_editable(p.block)
                .or_else(|| self.prev_editable(p.block))
            {
                Some(b) => b,
                // No text anywhere (a note of settings lines): the caret
                // waits at the block; Enter or typing adds a paragraph.
                None => return Pos::new(p.block.min(self.doc.blocks.len().saturating_sub(1)), 0),
            }
        };
        let text = &self.rich(block).text;
        let mut offset = p.offset.min(text.len());
        while !text.is_char_boundary(offset) {
            offset -= 1;
        }
        Pos::new(block, offset)
    }

    pub fn set_selection(&mut self, sel: Selection) {
        let head = self.left_source(sel.head);
        // Blocks read back may have moved the target; a caret then.
        self.sel = if head == self.clamp(sel.head) {
            Selection {
                anchor: self.clamp(sel.anchor),
                head,
            }
        } else {
            Selection::caret(head)
        };
        self.stored = None;
        self.history.close();
    }

    /// Position one `unit` away from `p`.
    pub fn step(&self, p: Pos, dir: Dir, unit: Unit) -> Pos {
        let text = &self.rich(p.block).text;
        match (dir, unit) {
            (Dir::Back, Unit::Document) => self.clamp(Pos::new(0, 0)),
            (Dir::Forward, Unit::Document) => {
                let last = self.prev_editable(self.doc.blocks.len()).unwrap_or(0);
                Pos::new(last, self.len(last))
            }
            (Dir::Back, Unit::Block) => Pos::new(p.block, 0),
            (Dir::Forward, Unit::Block) => Pos::new(p.block, text.len()),
            (Dir::Back, _) if p.offset == 0 => self
                .prev_editable(p.block)
                .map_or(p, |b| Pos::new(b, self.len(b))),
            (Dir::Forward, _) if p.offset == text.len() => {
                self.next_editable(p.block).map_or(p, |b| Pos::new(b, 0))
            }
            (Dir::Back, Unit::Grapheme) => Pos::new(p.block, nav::prev_grapheme(text, p.offset)),
            (Dir::Forward, Unit::Grapheme) => Pos::new(p.block, nav::next_grapheme(text, p.offset)),
            (Dir::Back, Unit::Word) => Pos::new(p.block, nav::prev_word(text, p.offset)),
            (Dir::Forward, Unit::Word) => Pos::new(p.block, nav::next_word(text, p.offset)),
        }
    }

    /// Move the caret, or extend the selection, by one unit. At the edge
    /// of bold, italic or code, a single step first crosses the Org
    /// delimiter, changing whether typed text gets the mark.
    pub fn move_caret(&mut self, dir: Dir, unit: Unit, extend: bool) {
        let sel = self.sel;
        if !extend && unit == Unit::Grapheme && sel.is_empty() && self.cross_delimiter(dir) {
            self.history.close();
            return;
        }
        // Arrows go into blocks without text of their own and through
        // them: the block opens as its Org text.
        if !extend && unit == Unit::Grapheme && sel.is_empty() {
            let i = sel.head.block;
            let at_end = sel.head.offset == self.len(i);
            if dir == Dir::Forward && at_end && self.opens_as_text(i + 1) {
                self.open_raw(i + 1, 0);
                self.history.close();
                return;
            }
            if dir == Dir::Back
                && sel.head.offset == 0
                && i > 0
                && self.opens_as_text(i - 1)
                && !matches!(self.doc.blocks[i].kind, BlockKind::Heading(_))
                && !self.in_code(i)
            {
                self.open_raw(i - 1, usize::MAX);
                self.history.close();
                return;
            }
        }
        // ← at the start of the title opens its `#+title:` line.
        if !extend
            && dir == Dir::Back
            && sel.is_empty()
            && sel.head.offset == 0
            && self.open_title_source(sel.head.block)
        {
            self.history.close();
            return;
        }
        // ← at the start of code opens its `#+begin_src` line.
        if !extend
            && dir == Dir::Back
            && sel.is_empty()
            && sel.head.offset == 0
            && self.in_code(sel.head.block)
            && self.raw != Some(sel.head.block)
        {
            self.open_code_source(sel.head.block);
            self.sel = Selection::caret(Pos::new(
                sel.head.block,
                self.code_source_len(sel.head.block),
            ));
            self.history.close();
            return;
        }
        // ← at the start of a heading title opens its Org prefix.
        if !extend
            && dir == Dir::Back
            && sel.is_empty()
            && sel.head.offset == 0
            && matches!(self.doc.blocks[sel.head.block].kind, BlockKind::Heading(_))
        {
            self.open_source(sel.head.block);
            self.history.close();
            return;
        }
        // → at the end of a heading title with tags steps into them.
        if !extend
            && dir == Dir::Forward
            && unit == Unit::Grapheme
            && sel.is_empty()
            && sel.head.offset == self.len(sel.head.block)
            && self
                .heading(sel.head.block)
                .is_some_and(|h| !h.tags.is_empty())
        {
            let i = sel.head.block;
            let gap = self.heading(i).map_or(1, |h| h.tags_gap.len().max(1));
            self.open_tags(i, None);
            // Just inside the first tag.
            self.sel = Selection::caret(Pos::new(i, sel.head.offset + gap + 1));
            self.history.close();
            return;
        }
        let head = if !extend && !sel.is_empty() && unit == Unit::Grapheme {
            match dir {
                Dir::Back => sel.start(),
                Dir::Forward => sel.end(),
            }
        } else {
            self.step(sel.head, dir, unit)
        };
        let anchor = if extend { sel.anchor } else { head };
        self.set_selection(Selection { anchor, head });
    }

    pub fn select_all(&mut self) {
        let start = self.step(self.sel.head, Dir::Back, Unit::Document);
        let end = self.step(self.sel.head, Dir::Forward, Unit::Document);
        self.set_selection(Selection {
            anchor: start,
            head: end,
        });
    }

    pub fn select_word(&mut self, p: Pos) {
        let p = self.clamp(p);
        let r = nav::word_at(&self.rich(p.block).text, p.offset);
        self.set_selection(Selection {
            anchor: Pos::new(p.block, r.start),
            head: Pos::new(p.block, r.end),
        });
    }

    pub fn select_block(&mut self, p: Pos) {
        let p = self.clamp(p);
        self.set_selection(Selection {
            anchor: Pos::new(p.block, 0),
            head: Pos::new(p.block, self.len(p.block)),
        });
    }

    pub fn undo(&mut self) -> bool {
        let done = self.history.undo(&mut self.doc, &mut self.sel);
        self.after_history(done)
    }

    pub fn redo(&mut self) -> bool {
        let done = self.history.redo(&mut self.doc, &mut self.sel);
        self.after_history(done)
    }

    fn after_history(&mut self, done: bool) -> bool {
        if done {
            self.raw = None;
            self.stored = None;
            self.version += 1;
        }
        done
    }

    pub(crate) fn begin(&mut self, group: Group) {
        // An edit elsewhere, or across blocks, reads the source line back
        // first so block positions stay valid.
        if self.depth == 0
            && let Some(open) = self.raw
            && (self.sel.head.block != open || self.sel.anchor.block != open)
        {
            self.reread(open);
        }
        if self.depth == 0 {
            self.history.before(group, &self.doc, self.sel);
        }
        self.depth += 1;
    }

    pub(crate) fn end(&mut self, group: Group) {
        self.depth -= 1;
        if self.depth == 0 {
            self.history.after(group, self.sel.head);
            self.version += 1;
        }
    }

    /// Step across one delimiter at the caret without moving through text.
    /// Closing delimiters are crossed inner mark first, opening ones outer
    /// mark first. Returns false when there is none to cross.
    pub fn cross_delimiter(&mut self, dir: Dir) -> bool {
        let p = self.sel.head;
        let r = self.rich(p.block);
        // Marks are stored outer first, so on equal ranges a later index
        // is the inner mark.
        let emphasis = |(_, m): &(usize, &org_model::Mark)| {
            m.kind.delimiter().is_some() && !m.range.is_empty()
        };
        let marks = || r.marks.iter().enumerate().filter(emphasis);
        let mut ending: Vec<_> = marks().filter(|(_, m)| m.range.end == p.offset).collect();
        let mut starting: Vec<_> = marks().filter(|(_, m)| m.range.start == p.offset).collect();
        ending.sort_by_key(|(i, m)| (m.range.len(), std::cmp::Reverse(*i)));
        starting.sort_by_key(|(i, m)| (std::cmp::Reverse(m.range.len()), *i));
        let ending: Vec<_> = ending.into_iter().map(|(_, m)| m).collect();
        let starting: Vec<_> = starting.into_iter().map(|(_, m)| m).collect();
        let mut typing = self.typing_marks();
        let inside = |k: &MarkKind, t: &[MarkKind]| t.contains(k);
        let change = match dir {
            Dir::Forward => ending
                .iter()
                .find(|m| inside(&m.kind, &typing))
                .map(|m| (m.kind.clone(), false))
                .or_else(|| {
                    let closed = ending.iter().all(|m| !inside(&m.kind, &typing));
                    starting
                        .iter()
                        .find(|m| closed && !inside(&m.kind, &typing))
                        .map(|m| (m.kind.clone(), true))
                }),
            Dir::Back => starting
                .iter()
                .rev()
                .find(|m| inside(&m.kind, &typing))
                .map(|m| (m.kind.clone(), false))
                .or_else(|| {
                    let opened = starting.iter().any(|m| inside(&m.kind, &typing));
                    ending
                        .iter()
                        .rev()
                        .find(|m| !opened && !inside(&m.kind, &typing))
                        .map(|m| (m.kind.clone(), true))
                }),
        };
        let Some((kind, add)) = change else {
            return false;
        };
        if add {
            typing.push(kind);
        } else {
            typing.retain(|k| *k != kind);
        }
        self.stored = Some(typing);
        true
    }

    /// Marks the next typed character will get.
    pub fn typing_marks(&self) -> Vec<MarkKind> {
        let p = self.sel.head;
        self.stored
            .clone()
            .unwrap_or_else(|| rich::marks_at(self.rich(p.block), p.offset))
    }

    /// Org source for the document.
    pub fn org(&self) -> String {
        org_syntax::write(&self.doc)
    }
}
