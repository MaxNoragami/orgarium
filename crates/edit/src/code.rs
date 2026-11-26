//! Code blocks (`#+begin_src`, `#+begin_example`, `#+begin_export`): their
//! lines are plain text, typed with no Org shortcuts. `#+begin_src python`
//! and Enter opens one, its `#+end_src` written for you.
use crate::{Editor, Group, Pos, Selection, empty_paragraph, rich};
use folio_doc::{Block, BlockKind, Rich, Verbatim};

/// The kinds of block whose lines are kept as written.
const CODE: [&str; 3] = ["src", "example", "export"];

impl Editor {
    /// Is block `i` a code block?
    pub fn in_code(&self, i: usize) -> bool {
        matches!(
            self.doc.blocks.get(i).map(|b| &b.kind),
            Some(BlockKind::Verbatim(_))
        )
    }

    /// Typing inside a code block: the text as it is.
    pub(crate) fn type_code(&mut self, s: &str) {
        let group = Group::Typing(self.sel.head.block);
        self.begin(group);
        if !self.sel.is_empty() {
            self.delete_selection();
        }
        let p = self.sel.head;
        rich::insert(self.rich_mut(p.block), p.offset, s, &[]);
        self.sel = Selection::caret(Pos::new(p.block, p.offset + s.len()));
        self.end(group);
    }

    /// Enter in a code block: a new line, indented like this one.
    pub(crate) fn code_newline(&mut self) {
        let p = self.sel.start();
        let text = &self.rich(p.block).text;
        let line_start = text[..p.offset].rfind('\n').map_or(0, |n| n + 1);
        let indent: String = text[line_start..p.offset]
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        self.begin(Group::Other);
        self.delete_selection();
        let p = self.sel.head;
        let s = format!("\n{indent}");
        rich::insert(self.rich_mut(p.block), p.offset, &s, &[]);
        self.sel = Selection::caret(Pos::new(p.block, p.offset + s.len()));
        self.end(Group::Other);
    }

    /// Tab and Shift+Tab in a code block: four spaces in or out at the
    /// start of the caret's line.
    pub(crate) fn code_indent(&mut self, outdent: bool) {
        let p = self.sel.head;
        let text = &self.rich(p.block).text;
        let start = text[..p.offset].rfind('\n').map_or(0, |n| n + 1);
        let spaces = text[start..]
            .chars()
            .take(4)
            .take_while(|c| *c == ' ')
            .count();
        self.begin(Group::Other);
        if outdent {
            rich::delete(self.rich_mut(p.block), start..start + spaces);
            let offset = p.offset.saturating_sub(spaces).max(start);
            self.sel = Selection::caret(Pos::new(p.block, offset));
        } else {
            rich::insert(self.rich_mut(p.block), start, "    ", &[]);
            self.sel = Selection::caret(Pos::new(p.block, p.offset + 4));
        }
        self.end(Group::Other);
    }

    /// A paragraph that is a typed opening line, `#+begin_src python`,
    /// becomes an empty code block with the caret inside.
    pub(crate) fn open_code(&mut self, i: usize) -> bool {
        let Some(BlockKind::Paragraph(p)) = self.doc.blocks.get(i).map(|b| &b.kind) else {
            return false;
        };
        let line = p.text.text.trim_end();
        let lower = line.to_ascii_lowercase();
        let Some(name) = lower.strip_prefix("#+begin_") else {
            return false;
        };
        let name = name.split_whitespace().next().unwrap_or("");
        if !CODE.contains(&name) || !p.text.marks.is_empty() || !p.text.atoms.is_empty() {
            return false;
        }
        // Close in the case it was opened in.
        let upper = line.starts_with("#+BEGIN_");
        let close = if upper {
            format!("#+END_{}", name.to_ascii_uppercase())
        } else {
            format!("#+end_{name}")
        };
        let code = Verbatim {
            open: line.to_owned(),
            body: Rich::default(),
            close,
        };
        self.begin(Group::Other);
        let trailing = std::mem::take(&mut self.doc.blocks[i].trailing);
        self.doc.blocks[i] = Block {
            trailing,
            ..Block::new(BlockKind::Verbatim(code))
        };
        self.sel = Selection::caret(Pos::new(i, 0));
        self.end(Group::Other);
        true
    }

    /// Down on the last line of a code block that ends the note: a new
    /// paragraph after it, to keep writing.
    pub fn leave_code(&mut self) -> bool {
        let p = self.sel.head;
        let last = p.block + 1 == self.doc.blocks.len();
        if !self.in_code(p.block) || !last || self.rich(p.block).text[p.offset..].contains('\n') {
            return false;
        }
        self.begin(Group::Other);
        self.doc.blocks.push(empty_paragraph(""));
        self.sel = Selection::caret(Pos::new(p.block + 1, 0));
        self.end(Group::Other);
        true
    }

    /// Backspace at the start of an empty code block: it goes, leaving an
    /// empty paragraph.
    pub(crate) fn remove_empty_code(&mut self, i: usize) -> bool {
        if !self.in_code(i) || !self.rich(i).text.is_empty() {
            return false;
        }
        self.begin(Group::Other);
        let trailing = std::mem::take(&mut self.doc.blocks[i].trailing);
        self.doc.blocks[i] = Block {
            trailing,
            ..empty_paragraph("")
        };
        self.sel = Selection::caret(Pos::new(i, 0));
        self.end(Group::Other);
        true
    }
}
