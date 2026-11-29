//! The page on the text core: the note's Org text drawn through its
//! decorations. Replaces the block editor once it does everything.
mod element;
mod input;
mod layout;
mod markers;
mod menu;
mod picker;
mod reuse;
mod runs;
mod view;

pub use view::TextPage;
