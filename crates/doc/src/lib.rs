//! Format-neutral document model for Folio notes.
//!
//! A note is a flat sequence of blocks. Headings carry a level and the
//! outline is derived from it, so caret movement and selection stay linear
//! across the whole page. Every block remembers the exact source it was read
//! from until it is edited, which keeps unedited parts of a file byte-identical.
mod block;
mod rich;
mod time;

pub use block::*;
pub use rich::*;
pub use time::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    /// Blank lines before the first block, verbatim.
    pub leading: String,
    pub blocks: Vec<Block>,
    pub final_newline: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub kind: BlockKind,
    /// Exact source lines of the block. `None` once the block is edited.
    pub source: Option<String>,
    /// Blank lines after the block, verbatim.
    pub trailing: String,
}

impl Block {
    pub fn new(kind: BlockKind) -> Self {
        Self {
            kind,
            source: None,
            trailing: String::new(),
        }
    }

    /// Drop remembered source so the block is written from its structure.
    pub fn forget_source(&mut self) {
        self.source = None;
        match &mut self.kind {
            BlockKind::Heading(h) => h.title.forget_sources(),
            BlockKind::Paragraph(p) => p.text.forget_sources(),
            BlockKind::ListItem(i) => i.text.forget_sources(),
            BlockKind::Footnote(f) => f.text.forget_sources(),
            BlockKind::Planning(p) => p.items.iter_mut().for_each(|i| i.source = None),
            BlockKind::Table(t) => t.rows.iter_mut().for_each(|r| {
                if let Row::Cells(cells) = r {
                    cells.iter_mut().for_each(Rich::forget_sources)
                }
            }),
            BlockKind::Container(c) => c.body.forget_sources(),
            _ => {}
        }
    }
}

impl Document {
    pub fn forget_sources(&mut self) {
        self.blocks.iter_mut().for_each(Block::forget_source);
    }
}
