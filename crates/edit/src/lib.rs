//! Editing a Folio document: caret, selection, typing, structure and undo.
//!
//! Positions address the editable text of a block (heading title,
//! paragraph, list item, footnote) by byte offset. Other blocks are skipped
//! by the caret. Every edited block drops its remembered source so it is
//! written in canonical Org; untouched blocks stay byte-identical.
mod clip;
mod edit;
mod fences;
mod history;
mod links;
mod live;
pub mod nav;
pub mod rich;
mod structure;

use folio_doc::{Block, BlockKind, Document, MarkKind, Paragraph, Rich};
pub use history::Group;
use history::History;
pub use links::{LinkKind, LinkSpan};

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
        _ => None,
    }
}

pub fn text_mut(b: &mut Block) -> Option<&mut Rich> {
    match &mut b.kind {
        BlockKind::Heading(h) => Some(&mut h.title),
        BlockKind::Paragraph(p) => Some(&mut p.text),
        BlockKind::ListItem(i) => Some(&mut i.text),
        BlockKind::Footnote(f) => Some(&mut f.text),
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
            self.next_editable(p.block)
                .or_else(|| self.prev_editable(p.block))
                .unwrap_or(0)
        };
        let text = &self.rich(block).text;
        let mut offset = p.offset.min(text.len());
        while !text.is_char_boundary(offset) {
            offset -= 1;
        }
        Pos::new(block, offset)
    }

    pub fn set_selection(&mut self, sel: Selection) {
        self.sel = Selection {
            anchor: self.clamp(sel.anchor),
            head: self.clamp(sel.head),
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

    /// Move the caret, or extend the selection, by one unit.
    pub fn move_caret(&mut self, dir: Dir, unit: Unit, extend: bool) {
        let sel = self.sel;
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
            self.stored = None;
            self.version += 1;
        }
        done
    }

    pub(crate) fn begin(&mut self, group: Group) {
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

    /// Marks the next typed character will get.
    pub fn typing_marks(&self) -> Vec<MarkKind> {
        let p = self.sel.head;
        self.stored
            .clone()
            .unwrap_or_else(|| rich::marks_at(self.rich(p.block), p.offset))
    }

    /// Org source for the document.
    pub fn org(&self) -> String {
        folio_org::write(&self.doc)
    }
}
