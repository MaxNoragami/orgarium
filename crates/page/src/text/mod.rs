//! The page on the text core: the note's Org text drawn through its decorations. Replaces the block editor once it does everything.
mod auto_scroll;
mod blink;
mod block;
mod breaker;
mod context;
mod element;
mod gutter;
mod input;
mod layout;
mod line;
mod links;
mod markers;
mod measure;
mod menu;
mod mouse;
mod notes;
mod picker;
mod reuse;
mod rows;
mod runs;
mod view;

pub use notes::NoteRef;
pub use view::TextPage;
