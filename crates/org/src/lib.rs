//! Org mode reading and writing.
//!
//! `parse` followed by `write` reproduces the input byte for byte. Edited
//! blocks are written in Org's canonical layout.
mod entities;
mod inline;
mod lines;
mod parse;
mod resume;
pub mod spans;
mod table;
mod time;
mod write;
mod write_rich;

use org_model::{Document, Rich, Timestamp};
pub use parse::Context;
pub use resume::{Above, Partial, opens_past_heading, parse_from};

/// Lowest priority given by `#+PRIORITIES: A C B`, or C by default.
pub fn lowest_priority(doc: &Document) -> char {
    doc.blocks
        .iter()
        .find_map(|b| match &b.kind {
            org_model::BlockKind::Keyword(k) if k.key.eq_ignore_ascii_case("priorities") => {
                k.value.text.split_whitespace().nth(1)?.chars().next()
            }
            _ => None,
        })
        .unwrap_or('C')
}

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

/// TODO states from `#+TODO:`, `#+SEQ_TODO:` and `#+TYP_TODO:` lines:
/// words before `|` are open, words after are done; without `|` the last
/// word is done. Defaults to TODO and DONE.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TodoKeywords {
    pub open: Vec<String>,
    pub done: Vec<String>,
}

impl TodoKeywords {
    pub fn of(doc: &Document) -> Self {
        let (mut open, mut done) = (Vec::new(), Vec::new());
        for b in &doc.blocks {
            let org_model::BlockKind::Keyword(k) = &b.kind else {
                continue;
            };
            if !["todo", "seq_todo", "typ_todo"].contains(&k.key.to_ascii_lowercase().as_str()) {
                continue;
            }
            let words: Vec<String> = k
                .value
                .text
                .split_whitespace()
                .map(|w| w.split('(').next().unwrap_or(w).to_owned())
                .collect();
            match words.iter().position(|w| w == "|") {
                Some(bar) => {
                    open.extend(words[..bar].iter().cloned());
                    done.extend(words[bar + 1..].iter().cloned());
                }
                None if !words.is_empty() => {
                    open.extend(words[..words.len() - 1].iter().cloned());
                    done.push(words[words.len() - 1].clone());
                }
                None => {}
            }
        }
        if open.is_empty() && done.is_empty() {
            return Self {
                open: vec!["TODO".into()],
                done: vec!["DONE".into()],
            };
        }
        Self { open, done }
    }

    /// The state after `current`, cycling through none at the end.
    pub fn next(&self, current: Option<&str>, forward: bool) -> Option<String> {
        let all: Vec<&String> = self.open.iter().chain(&self.done).collect();
        let at = current.and_then(|c| all.iter().position(|k| *k == c));
        let n = all.len() as isize + 1;
        let i = at.map_or(0, |i| i as isize + 1);
        let next = (i + if forward { 1 } else { -1 }).rem_euclid(n);
        (next > 0).then(|| all[next as usize - 1].clone())
    }

    pub fn is_done(&self, keyword: &str) -> bool {
        self.done.iter().any(|d| d == keyword)
    }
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
