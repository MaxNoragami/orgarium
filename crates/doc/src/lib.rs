//! What the parser reads from a note: a flat sequence of blocks, each with the exact source it was read from.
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
    /// Exact source lines of the block.
    pub source: String,
    /// Blank lines after the block, verbatim.
    pub trailing: String,
}
