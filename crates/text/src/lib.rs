//! The note is its Org text. Blocks are read from the text after every
//! edit, with where each sits in it; edits are text replaced.
mod commands;
mod deco;
mod edit;
mod select;
mod shown;
mod undo;
pub use deco::{Bullet, Deco, DecoKind, Face, Reveal, Widget};
pub use edit::{Dir, Selection, TextEditor, Unit};
use org_model::{Block, Document};
pub use select::{Granularity, spanning};
pub use shown::{Piece, Shown};
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_REVISION: AtomicU64 = AtomicU64::new(1);

pub struct Note {
    text: String,
    doc: Arc<Document>,
    revision: u64,
    /// Where each block's lines are in the text, without the newline
    /// that ends its last line.
    lines: Vec<Range<usize>>,
}

impl Note {
    pub fn new(text: impl Into<String>) -> Self {
        let mut note = Note {
            text: text.into(),
            doc: Arc::default(),
            revision: 0,
            lines: Vec::new(),
        };
        note.read();
        note
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Changes whenever the source is replaced, including undo/redo.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The blocks as read from the text.
    pub fn doc(&self) -> &Document {
        &self.doc
    }

    /// Keep the parsed blocks for comparison across edits without copying them.
    pub fn doc_snapshot(&self) -> Arc<Document> {
        self.doc.clone()
    }

    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Block `i`, and where its lines are in the text.
    pub fn block(&self, i: usize) -> Option<(&Block, Range<usize>)> {
        Some((self.doc.blocks.get(i)?, self.lines.get(i)?.clone()))
    }

    pub fn blocks(&self) -> impl Iterator<Item = (usize, &Block, Range<usize>)> {
        self.doc
            .blocks
            .iter()
            .zip(&self.lines)
            .enumerate()
            .map(|(i, (b, r))| (i, b, r.clone()))
    }

    /// The block whose lines hold `offset`, or the nearest before it
    /// (blank lines belong to the block above them).
    pub fn block_at(&self, offset: usize) -> Option<usize> {
        let n = self.lines.partition_point(|r| r.start <= offset);
        n.checked_sub(1)
    }

    /// Replace `range` of the text with `with`, and read the blocks again.
    pub fn replace(&mut self, range: Range<usize>, with: &str) {
        self.text.replace_range(range, with);
        self.read();
    }

    fn read(&mut self) {
        self.revision = NEXT_REVISION.fetch_add(1, Ordering::Relaxed);
        self.doc = Arc::new(org_syntax::parse(&self.text));
        self.lines.clear();
        let mut at = self.doc.leading.len();
        for b in &self.doc.blocks {
            let own = match &b.source {
                Some(s) => s.len(),
                None => single(b).len(),
            };
            let end = (at + own).min(self.text.len());
            let lines_end = if self.text[..end].ends_with('\n') {
                end - 1
            } else {
                end
            };
            self.lines.push(at..lines_end);
            at = end + b.trailing.len();
        }
    }
}

fn single(b: &Block) -> String {
    let mut b = b.clone();
    b.trailing.clear();
    org_syntax::write(&Document {
        blocks: vec![b],
        final_newline: true,
        ..Document::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &str = "\n#+title: T\n\n* TODO Head :a:\nSCHEDULED: <2026-11-28 Sat>\nText *bold*\nmore\n\n| a | b |\n|---+---|\n- item\n";

    #[test]
    fn blocks_know_their_lines() {
        let note = Note::new(NOTE);
        let lines: Vec<&str> = note.blocks().map(|(_, _, r)| &NOTE[r]).collect();
        assert_eq!(
            lines,
            [
                "#+title: T",
                "* TODO Head :a:",
                "SCHEDULED: <2026-11-28 Sat>",
                "Text *bold*\nmore",
                "| a | b |\n|---+---|",
                "- item",
            ]
        );
        assert_eq!(note.block_at(0), None, "the leading blank line");
        assert_eq!(note.block_at(14), Some(1));
        assert_eq!(note.block_at(NOTE.len()), Some(5));
    }

    #[test]
    fn edits_are_text_and_the_blocks_follow() {
        let mut note = Note::new("* Head\nText\n");
        note.replace(0..1, "**");
        assert_eq!(note.text(), "** Head\nText\n");
        let (b, r) = note.block(0).unwrap();
        assert!(matches!(&b.kind, org_model::BlockKind::Heading(h) if h.level == 2));
        assert_eq!(r, 0..7);
    }

    #[test]
    fn final_block_without_newline_ends_at_eof() {
        for text in ["First", "* Heading", "First\nSecond", "First\n\nLast"] {
            let note = Note::new(text);
            let (_, _, last) = note.blocks().last().unwrap();
            assert_eq!(last.end, text.len(), "block range for {text:?}");
        }
    }
}
