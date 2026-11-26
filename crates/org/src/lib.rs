//! Org mode reading and writing for Folio documents.
//!
//! `parse` followed by `write` reproduces the input byte for byte. Edited
//! blocks are written in Org's canonical layout.
mod entities;
mod inline;
mod lines;
mod parse;
mod table;
mod time;
mod write;
mod write_rich;

use folio_doc::{Document, Rich, Timestamp};

pub fn parse(src: &str) -> Document {
    let final_newline = src.is_empty() || src.ends_with('\n');
    let text = if final_newline {
        src.to_owned()
    } else {
        format!("{src}\n")
    };
    let cx = parse::Context::scan(&text);
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut doc = parse::blocks(&lines, &cx);
    doc.final_newline = final_newline;
    doc
}

pub fn write(doc: &Document) -> String {
    write::document(doc)
}

pub fn parse_inline(s: &str) -> Rich {
    inline::parse(s)
}

pub fn write_inline(r: &Rich) -> String {
    write::rich(r)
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
