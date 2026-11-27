//! Any block without text of its own (a table, a drawer, a settings line,
//! a LaTeX environment, results) opens as its Org text when the caret
//! goes there, and is read back when it leaves: every block can be edited
//! and deleted.
use crate::{Editor, Pos, Selection, empty_paragraph};
use org_model::{Block, BlockKind, Document, Paragraph, Rich};

impl Editor {
    /// Can block `i` open as its Org text? Blocks with text of their own
    /// are edited as text already; hidden fence lines go with their quote.
    pub fn opens_as_text(&self, i: usize) -> bool {
        matches!(
            self.doc.blocks.get(i).map(|b| &b.kind),
            Some(
                BlockKind::Drawer(_)
                    | BlockKind::Table(_)
                    | BlockKind::Literal(_)
                    | BlockKind::Planning(_)
            )
        )
    }

    /// Show block `i` as its Org text, the caret at `offset` (clamped).
    /// Not an edit: nothing changes until the text does.
    pub fn open_raw(&mut self, i: usize, offset: usize) -> bool {
        if !self.opens_as_text(i) {
            return false;
        }
        self.open_raw_any(i, offset)
    }

    /// ← or Backspace at the start of the title or a setting's value: the
    /// whole `#+key: value` line as text, the caret where it was.
    pub(crate) fn open_title_source(&mut self, i: usize) -> bool {
        let prefix = match self.doc.blocks.get(i).map(|b| &b.kind) {
            Some(BlockKind::Title(t)) => t.indent.len() + 2 + t.key.len() + 1 + t.gap.len(),
            Some(BlockKind::Keyword(k)) => k.indent.len() + 2 + k.key.len() + 1 + k.gap.len(),
            _ => return false,
        };
        let offset = self.sel.head.offset;
        self.open_raw_any(i, prefix + offset)
    }

    fn open_raw_any(&mut self, i: usize, offset: usize) -> bool {
        if let Some(open) = self.raw.filter(|&r| r != i) {
            let grew = if self.raw_block {
                self.reread_raw(open)
            } else {
                self.reread(open);
                0
            };
            if open < i {
                return self.open_raw(i.saturating_add_signed(grew), offset);
            }
        }
        let kind = self.doc.blocks[i].kind.clone();
        let mut one = self.doc.blocks[i].clone();
        one.trailing.clear();
        let text = org_syntax::write(&Document {
            blocks: vec![one],
            ..Document::default()
        })
        .trim_end_matches('\n')
        .to_owned();
        let block = &mut self.doc.blocks[i];
        block.kind = BlockKind::Paragraph(Paragraph {
            indent: String::new(),
            text: Rich::plain(text.clone()),
        });
        block.source = None;
        self.raw = Some(i);
        self.raw_block = true;
        self.raw_lines = !matches!(
            kind,
            BlockKind::Keyword(_) | BlockKind::Title(_) | BlockKind::Planning(_)
        );
        let mut at = offset.min(text.len());
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        self.sel = Selection::caret(Pos::new(i, at));
        true
    }

    /// The block open as its Org text, if any.
    pub fn raw_block(&self) -> Option<usize> {
        self.raw.filter(|_| self.raw_block)
    }

    /// Read block `i` back from its Org text: the same kind changed, other
    /// blocks, or nothing if the text is gone. Returns the change in the
    /// number of blocks.
    pub(crate) fn reread_raw(&mut self, i: usize) -> isize {
        if self.raw == Some(i) {
            self.raw = None;
            self.raw_block = false;
        }
        let Some(BlockKind::Paragraph(p)) = self.doc.blocks.get(i).map(|b| &b.kind) else {
            return 0;
        };
        let text = p.text.text.clone();
        // A planning line or a drawer reads as one only under its heading.
        let context: Vec<Block> = match i.checked_sub(1).map(|j| &self.doc.blocks[j]) {
            Some(b) if matches!(b.kind, BlockKind::Heading(_) | BlockKind::Planning(_)) => {
                let mut b = b.clone();
                b.trailing.clear();
                vec![b]
            }
            _ => Vec::new(),
        };
        let mut org = org_syntax::write(&Document {
            blocks: context.clone(),
            ..Document::default()
        });
        if !org.is_empty() && !org.ends_with('\n') {
            org.push('\n');
        }
        org.push_str(&text);
        org.push('\n');
        let mut parsed = org_syntax::parse(&org);
        parsed.forget_sources();
        let mut blocks: Vec<Block> = parsed
            .blocks
            .split_off(context.len().min(parsed.blocks.len()));
        // The text emptied: the block is gone.
        blocks.retain(
            |b| !matches!(&b.kind, BlockKind::Paragraph(p) if p.text.text.trim().is_empty()),
        );
        let trailing = std::mem::take(&mut self.doc.blocks[i].trailing);
        let n = blocks.len();
        if let Some(last) = blocks.last_mut() {
            last.trailing = trailing;
        }
        self.doc.blocks.splice(i..=i, blocks);
        if self.doc.blocks.is_empty() {
            self.doc.blocks.push(empty_paragraph(""));
        }
        self.sel = Selection::caret(self.clamp(Pos::new(i.min(self.doc.blocks.len() - 1), 0)));
        n as isize - 1
    }

    /// Enter inside a table, drawer or the like open as text: a new line,
    /// as in its Org. (A settings line finishes on Enter instead.)
    pub(crate) fn raw_newline(&mut self) -> bool {
        let here = self.sel.head.block;
        if self.raw_block() != Some(here) || !self.raw_lines {
            return false;
        }
        self.type_raw("\n");
        true
    }

    /// Typing in a block open as text: the characters as they are.
    pub(crate) fn type_raw(&mut self, s: &str) {
        let group = crate::Group::Typing(self.sel.head.block);
        self.begin(group);
        if !self.sel.is_empty() {
            self.delete_selection();
        }
        let p = self.sel.head;
        crate::rich::insert(self.rich_mut(p.block), p.offset, s, &[]);
        self.sel = Selection::caret(Pos::new(p.block, p.offset + s.len()));
        self.end(group);
    }
}
