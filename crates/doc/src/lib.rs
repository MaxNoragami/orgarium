mod block;
mod rich;
mod time;

pub use block::*;
pub use rich::*;
pub use time::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    pub leading: String,
    pub blocks: Vec<Block>,
    pub final_newline: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub kind: BlockKind,
    pub source: String,
    pub trailing: String,
}
