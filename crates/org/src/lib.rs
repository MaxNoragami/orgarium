//! Org mode reading, and the little writing edits need.
//!
//! `parse` followed by `write` reproduces the input byte for byte.
mod entities;
mod heading;
mod inline;
mod lines;
mod link;
mod parse;
mod resume;
pub mod spans;
mod table;
mod time;
mod todo;
mod write;

pub use heading::{HeadingParts, heading_parts, priority_value};
pub use lines::columns;
use org_model::{Document, Rich, Table, Timestamp};
pub use parse::Context;
pub use resume::{Above, Partial, parse_from};
pub use table::separator_columns;
pub use todo::{TodoKeywords, todo_declarations, todo_line, todo_name};

/// The priorities a note uses: highest, lowest, and the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Priorities {
    pub highest: char,
    pub lowest: char,
    pub default: char,
}

/// The priorities `#+PRIORITIES: A C B` gives, each missing one as Org's own: A, C, and B.
pub fn priorities(doc: &Document) -> Priorities {
    let given = doc.blocks.iter().find_map(|b| match &b.kind {
        org_model::BlockKind::Keyword(k) if k.key.eq_ignore_ascii_case("priorities") => {
            Some(k.value.text.clone())
        }
        _ => None,
    });
    let given = given.unwrap_or_default();
    let mut words = given.split_whitespace().map(|w| w.chars().next());
    let mut next = |or: char| words.next().flatten().unwrap_or(or);
    Priorities {
        highest: next('A'),
        lowest: next('C'),
        default: next('B'),
    }
}

pub fn parse(src: &str) -> Document {
    let final_newline = src.is_empty() || src.ends_with('\n');
    let text = if final_newline {
        src.to_owned()
    } else {
        format!("{src}\n")
    };
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let unread = parse::Context {
        todo: None,
        top_level: true,
    };
    let mut doc = parse::blocks(&lines, &unread);
    let todo = TodoKeywords::of(&doc).words();
    parse::interpret_headings(&mut doc, &todo);
    doc.final_newline = final_newline;
    doc
}

pub fn write(doc: &Document) -> String {
    write::document(doc)
}

pub fn parse_inline(s: &str) -> Rich {
    inline::parse(s)
}

/// `t` aligned as `org-table-align` aligns it, cell text as written.
pub fn align_table(t: &Table) -> String {
    let mut out = String::new();
    table::write(t, &mut out);
    out
}

pub fn parse_timestamp(s: &str) -> Option<(Timestamp, usize)> {
    time::parse(s)
}

/// UTF-8 form of an Org entity name, e.g. `alpha` → `α`.
pub fn entity(name: &str) -> Option<&'static str> {
    entities::utf8(name)
}

pub fn write_timestamp(t: &Timestamp) -> String {
    time::write(t)
}
