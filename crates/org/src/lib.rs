//! Org mode reading, and the little writing edits need.
//!
//! `parse` followed by `write` reproduces the input byte for byte.
mod closers;
mod entities;
mod heading;
mod inline;
mod lines;
mod link;
pub use link::{escape as escape_link, unescape as unescape_link};
mod opaque;
mod parse;
mod resume;
pub mod spans;
mod table;
pub mod tags;
mod time;
mod todo;
mod write;

pub use heading::{HeadingParts, heading_parts, priority_text};
pub use inline::{POST as MARK_POST, PRE as MARK_PRE, is_ws as is_mark_space};
pub use lines::{columns, width};
use org_model::{Document, Priority, Rich, Table, Timestamp};
pub use parse::Context;
pub use resume::{Above, Partial, open_ended, parse_from};
pub use table::separator_columns;
pub use todo::{TodoKeywords, todo_declarations, todo_line, todo_name};

/// The priorities a note uses: highest, lowest, and the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Priorities {
    pub highest: Priority,
    pub lowest: Priority,
    pub default: Priority,
}

impl Priorities {
    /// Whether Org's commands take `p` here: a number or a capital letter, from the highest to the lowest.
    pub fn allow(&self, p: Priority) -> bool {
        p.settable() && (self.highest..=self.lowest).contains(&p)
    }
}

/// The priorities `#+PRIORITIES: A C B` gives, or Org's own, A, C and B, unless it names all three. Each is read as `org-priority-to-value` reads it: a number in it, or its first character.
pub fn priorities(doc: &Document) -> Priorities {
    let value = |w: &str| {
        let digits: String = w
            .chars()
            .skip_while(|c| !c.is_ascii_digit())
            .take_while(char::is_ascii_digit)
            .collect();
        match digits.is_empty() {
            false => digits.parse::<u8>().ok().map(Priority),
            true => w.bytes().next().map(Priority),
        }
    };
    let given = doc.blocks.iter().find_map(|b| match &b.kind {
        org_model::BlockKind::Keyword(k) if k.key.eq_ignore_ascii_case("priorities") => {
            let words: Vec<Option<Priority>> = k.value.text.split_whitespace().map(value).collect();
            match words[..] {
                [Some(highest), Some(lowest), Some(default), ..] => Some(Priorities {
                    highest,
                    lowest,
                    default,
                }),
                _ => None,
            }
        }
        _ => None,
    });
    given.unwrap_or(Priorities {
        highest: Priority(b'A'),
        lowest: Priority(b'C'),
        default: Priority(b'B'),
    })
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
