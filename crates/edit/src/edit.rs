//! Text edits: typing, deleting, formatting.
use crate::{Dir, Editor, Group, Pos, Selection, Unit, rich, text_mut};
use org_model::{BlockKind, Heading, ListItem, MarkKind, Paragraph, Rich};

impl Editor {
    /// Remove the selected text, joining the blocks at its ends.
    pub(crate) fn delete_selection(&mut self) {
        let (s, e) = (self.sel.start(), self.sel.end());
        if s == e {
            return;
        }
        // Retyped text gets back what it replaces, links included.
        let first_char: Vec<MarkKind> =
            rich::marks_over(self.rich(s.block), s.offset..s.offset + 1);
        if s.block == e.block {
            rich::delete(self.rich_mut(s.block), s.offset..e.offset);
        } else {
            let end_len = self.len(e.block);
            let tail = rich::slice(self.rich(e.block), e.offset..end_len);
            let trailing = self.doc.blocks[e.block].trailing.clone();
            let len = self.len(s.block);
            rich::delete(self.rich_mut(s.block), s.offset..len);
            rich::append(self.rich_mut(s.block), tail);
            self.doc.blocks.drain(s.block + 1..=e.block);
            self.doc.blocks[s.block].trailing = trailing;
            self.renumber_around(s.block);
        }
        self.sel = Selection::caret(s);
        self.repair_fences();
        self.stored = self.after_delete(first_char);
    }

    /// Marks for typing after a deletion: those of the deleted text plus
    /// those at the caret. Retyping a deleted first letter stays bold, and
    /// backspacing back to the end of a bold word types bold.
    fn after_delete(&self, deleted: Vec<MarkKind>) -> Option<Vec<MarkKind>> {
        if deleted.is_empty() {
            return None;
        }
        let p = self.sel.head;
        let mut marks = rich::marks_at(self.rich(p.block), p.offset);
        for m in deleted {
            if !marks.contains(&m) {
                marks.push(m);
            }
        }
        Some(marks)
    }

    /// The caret rests on a block with no text (only settings lines in the
    /// note): a paragraph after it to write in.
    pub(crate) fn ensure_text_here(&mut self) {
        let i = self.sel.head.block;
        if self.editable(i) {
            return;
        }
        let at = (i + 1).min(self.doc.blocks.len());
        self.doc.blocks.insert(at, crate::empty_paragraph(""));
        self.sel = Selection::caret(Pos::new(at, 0));
    }

    /// Type text at the caret, replacing the selection.
    pub fn type_text(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        self.ensure_text_here();
        // A block open as text, or a setting's value: the characters as
        // they are, no Org shortcuts.
        let plain = self.raw_block() == Some(self.sel.head.block)
            || matches!(
                self.doc.blocks[self.sel.head.block].kind,
                BlockKind::Keyword(_)
            );
        if plain && self.sel.anchor.block == self.sel.head.block && !s.contains('\n') {
            return self.type_raw(s);
        }
        if self.in_code(self.sel.head.block) && self.sel.anchor.block == self.sel.head.block {
            return self.type_code(s);
        }
        if s.contains('\n') {
            self.paste_plain(s);
            return;
        }
        let group = Group::Typing(self.sel.head.block);
        self.begin(group);
        if !self.sel.is_empty() {
            self.delete_selection();
        }
        let p = self.sel.head;
        let marks = self.typing_marks();
        rich::insert(self.rich_mut(p.block), p.offset, s, &marks);
        self.sel = Selection::caret(Pos::new(p.block, p.offset + s.len()));
        // Formatting chosen by a toggle or a deletion lasts for the typing
        // burst; moving the caret ends it.
        if self.stored.is_some() {
            self.stored = Some(marks);
        }
        if s == " " {
            self.autoformat(p.block);
        }
        self.end(group);
        let here = self.sel.head.block;
        if s == " " && self.raw != Some(here) {
            self.heading_shortcut(here);
        }
        if crate::live::triggers(s) {
            self.live_markup(self.sel.head.block);
        }
    }

    /// Soft line break inside the block (Shift+Enter).
    pub fn line_break(&mut self) {
        let p = self.sel.head;
        if self.in_code(p.block) {
            return self.code_newline();
        }
        match &mut self.doc.blocks[p.block].kind {
            BlockKind::Heading(_) => return self.enter(),
            BlockKind::ListItem(item) if item.hang.is_empty() => {
                item.hang = format!("{}{}", item.indent, " ".repeat(item.marker.chars().count()));
            }
            _ => {}
        }
        self.begin(Group::Other);
        self.delete_selection();
        let p = self.sel.head;
        let marks = self.typing_marks();
        rich::insert(self.rich_mut(p.block), p.offset, "\n", &marks);
        self.sel = Selection::caret(Pos::new(p.block, p.offset + 1));
        self.end(Group::Other);
    }

    /// Backspace / Delete by `unit`.
    pub fn delete(&mut self, dir: Dir, unit: Unit) {
        if !self.sel.is_empty() {
            self.begin(Group::Other);
            self.delete_selection();
            self.end(Group::Other);
            return;
        }
        let p = self.sel.head;
        if dir == Dir::Back && p.offset == 0 && self.remove_empty_code(p.block) {
            return;
        }
        // A block open as text keeps to itself; emptied, Backspace removes
        // it and goes on to the block before.
        if self.raw_block() == Some(p.block) {
            let edge = match dir {
                Dir::Back => p.offset == 0,
                Dir::Forward => p.offset == self.len(p.block),
            };
            if edge {
                if dir == Dir::Back && self.len(p.block) == 0 {
                    self.begin(Group::Other);
                    self.reread_raw(p.block);
                    if let Some(prev) = self.prev_editable(p.block.min(self.doc.blocks.len())) {
                        self.sel = Selection::caret(Pos::new(prev, self.len(prev)));
                    }
                    self.end(Group::Other);
                }
                return;
            }
        }
        // Backspace at the start of the title opens its `#+title:` line.
        if dir == Dir::Back && p.offset == 0 && self.open_title_source(p.block) {
            return;
        }
        // Backspace at the start of code opens its `#+begin_src` line.
        if dir == Dir::Back && p.offset == 0 && self.in_code(p.block) && self.raw != Some(p.block) {
            self.open_code_source(p.block);
            let end = self.code_source_len(p.block);
            self.sel = Selection::caret(Pos::new(p.block, end));
            return;
        }
        // Backspace at the start of a heading title opens its Org prefix.
        if dir == Dir::Back
            && p.offset == 0
            && matches!(self.doc.blocks[p.block].kind, BlockKind::Heading(_))
        {
            self.open_source(p.block);
            return;
        }
        let at_edge = match dir {
            Dir::Back => p.offset == 0,
            Dir::Forward => p.offset == self.len(p.block),
        };
        if at_edge {
            let possible = match dir {
                Dir::Back => self.can_backspace_at_start(p.block),
                Dir::Forward => {
                    self.editable(p.block + 1)
                        && !self.in_code(p.block)
                        && !self.in_code(p.block + 1)
                }
            };
            if possible {
                self.begin(Group::Other);
                match dir {
                    Dir::Back => self.backspace_at_start(p.block),
                    Dir::Forward => self.join_next(p.block),
                };
                self.end(Group::Other);
            }
            return;
        }
        let group = Group::Deleting(p.block);
        self.begin(group);
        let other = self.step(p, dir, unit);
        let range = p.offset.min(other.offset)..p.offset.max(other.offset);
        let deleted: Vec<MarkKind> = rich::marks_over(self.rich(p.block), range.clone());
        rich::delete(self.rich_mut(p.block), range.clone());
        self.sel = Selection::caret(Pos::new(p.block, range.start));
        self.stored = self.after_delete(deleted);
        self.end(group);
    }

    /// Toggle a mark on the selection, or for the next typed text.
    pub fn toggle_mark(&mut self, kind: MarkKind) {
        if self.sel.is_empty() {
            let mut marks = self.typing_marks();
            match marks.iter().position(|m| *m == kind) {
                Some(i) => {
                    marks.remove(i);
                }
                None => marks.push(kind),
            }
            self.stored = Some(marks);
            return;
        }
        self.begin(Group::Other);
        let (s, e) = (self.sel.start(), self.sel.end());
        let blocks: Vec<usize> = (s.block..=e.block).filter(|&i| self.editable(i)).collect();
        let ranges: Vec<_> = blocks
            .iter()
            .filter_map(|&i| self.sel.range_in(i, self.len(i)).map(|r| (i, r)))
            .filter(|(_, r)| !r.is_empty())
            .collect();
        let all = ranges
            .iter()
            .all(|(i, r)| rich::has_mark(self.rich(*i), r.clone(), &kind));
        for (i, r) in ranges {
            if all {
                rich::remove_mark(self.rich_mut(i), r, &kind);
            } else {
                rich::add_mark(self.rich_mut(i), r, kind.clone());
            }
        }
        self.end(Group::Other);
    }

    /// Turn the caret's block into a heading of `level`, or a paragraph at 0.
    pub fn set_heading(&mut self, level: usize) {
        self.begin(Group::Other);
        let (s, e) = (self.sel.start(), self.sel.end());
        for i in s.block..=e.block {
            if self.editable(i) {
                self.convert(i, level);
            }
        }
        self.end(Group::Other);
    }

    pub(crate) fn convert(&mut self, i: usize, level: usize) {
        let block = &mut self.doc.blocks[i];
        let text = std::mem::take(text_mut(block).expect("editable"));
        block.source = None;
        block.kind = match (&block.kind, level) {
            (_, 0) => BlockKind::Paragraph(Paragraph {
                indent: String::new(),
                text,
            }),
            (BlockKind::Heading(h), _) => BlockKind::Heading(Heading {
                level,
                title: text,
                ..h.clone()
            }),
            (_, _) => BlockKind::Heading(Heading {
                level,
                keyword: None,
                priority: None,
                title: text,
                tags: Vec::new(),
                tags_gap: String::new(),
                tail: String::new(),
            }),
        };
        self.separate(i);
    }

    /// Markdown-style shortcuts typed at the start of a paragraph.
    fn autoformat(&mut self, i: usize) {
        if self.raw == Some(i) || matches!(self.doc.blocks[i].kind, BlockKind::Heading(_)) {
            return;
        }
        let BlockKind::Paragraph(p) = &self.doc.blocks[i].kind else {
            return self.checkbox_shortcut(i);
        };
        if !p.indent.is_empty() {
            return;
        }
        let caret = self.sel.head.offset;
        let prefix = p.text.text[..caret].to_owned();
        let stars = prefix.trim_end().len();
        let heading = stars > 0 && prefix[..stars].bytes().all(|b| b == b'*');
        if prefix == "> " {
            rich::delete(self.rich_mut(i), 0..caret);
            self.sel = Selection::caret(Pos::new(i, 0));
            self.quote(i);
            return;
        }
        let bullet = prefix == "- " || prefix == "+ ";
        let number = prefix.len() >= 3
            && prefix.ends_with(". ")
            && prefix[..prefix.len() - 2]
                .bytes()
                .all(|b| b.is_ascii_digit());
        if !(heading || bullet || number) {
            return;
        }
        rich::delete(self.rich_mut(i), 0..caret);
        if heading {
            self.convert(i, stars);
        } else {
            let block = &mut self.doc.blocks[i];
            let text = std::mem::take(text_mut(block).expect("paragraph"));
            block.kind = BlockKind::ListItem(ListItem {
                indent: String::new(),
                marker: prefix,
                text,
                hang: String::new(),
            });
            self.renumber_around(i);
        }
        self.sel = Selection::caret(Pos::new(i, 0));
    }

    /// A TODO keyword (any case) or `[#a]` typed at the start of a heading
    /// title becomes the heading's state or priority, written as Org needs
    /// it. Its own undo step: Ctrl+Z gives the typed word back.
    fn heading_shortcut(&mut self, i: usize) {
        if !matches!(self.doc.blocks[i].kind, BlockKind::Heading(_)) {
            return;
        }
        let caret = self.sel.head.offset;
        let typed = self.rich(i).text[..caret].trim_end().to_owned();
        let keywords = org_syntax::TodoKeywords::of(&self.doc);
        let BlockKind::Heading(h) = &self.doc.blocks[i].kind else {
            return;
        };
        let keyword = keywords
            .open
            .iter()
            .chain(&keywords.done)
            .find(|k| k.eq_ignore_ascii_case(&typed))
            .filter(|_| h.keyword.is_none() && h.priority.is_none())
            .cloned();
        // `[#A]`, or `[A]` as people often write it.
        let b = typed.as_bytes();
        let letter = match b {
            [b'[', b'#', c, b']'] | [b'[', c, b']'] if c.is_ascii_alphabetic() => Some(*c),
            _ => None,
        };
        let priority = letter
            .map(|c| (c as char).to_ascii_uppercase())
            .filter(|_| h.priority.is_none());
        if keyword.is_none() && priority.is_none() {
            return;
        }
        self.begin(Group::Other);
        if let BlockKind::Heading(h) = &mut self.doc.blocks[i].kind {
            if keyword.is_some() {
                h.keyword = keyword;
            } else {
                h.priority = priority;
            }
        }
        rich::delete(self.rich_mut(i), 0..caret);
        self.sel = Selection::caret(Pos::new(i, 0));
        self.end(Group::Other);
    }

    /// `[ ] ` typed at the start of a list item becomes its checkbox.
    fn checkbox_shortcut(&mut self, i: usize) {
        let caret = self.sel.head.offset;
        let BlockKind::ListItem(item) = &mut self.doc.blocks[i].kind else {
            return;
        };
        let typed = &item.text.text[..caret];
        if !matches!(typed, "[ ] " | "[] " | "[x] " | "[X] ") || item.checkbox().is_some() {
            return;
        }
        let mark = if typed.contains(['x', 'X']) {
            "[X] "
        } else {
            "[ ] "
        };
        item.marker.push_str(mark);
        rich::delete(self.rich_mut(i), 0..caret);
        self.sel = Selection::caret(Pos::new(i, 0));
    }

    /// Check or uncheck the checkbox of list item `i`.
    pub fn toggle_checkbox(&mut self, i: usize) {
        let Some(BlockKind::ListItem(item)) = self.doc.blocks.get(i).map(|b| &b.kind) else {
            return;
        };
        let Some(state) = item.checkbox() else {
            return;
        };
        self.begin(Group::Other);
        let block = &mut self.doc.blocks[i];
        block.source = None;
        if let BlockKind::ListItem(item) = &mut block.kind
            && let Some(at) = item.marker.rfind('[')
        {
            let next = if state == ' ' { "X" } else { " " };
            item.marker.replace_range(at + 1..at + 2, next);
        }
        self.end(Group::Other);
    }

    /// Replace the text of block `i` wholesale (used by tests and paste).
    pub fn set_text(&mut self, i: usize, text: Rich) {
        *self.rich_mut(i) = text;
    }
}
