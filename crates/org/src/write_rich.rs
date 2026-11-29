//! Writing rich text as Org inline markup.
//!
//! Marks may overlap or touch whitespace after editing. Writing happens in
//! two passes: split marks into well-nested pieces, then emit delimiters,
//! moving edge whitespace outside and inserting a zero-width space wherever
//! Org would otherwise not recognize a delimiter (e.g. inside a word).
use crate::inline::{is_ws, needs_separator, needs_separator_after};
use org_model::{ATOM, Atom, AtomKind, MarkKind, MathDelim, Rich};
use std::ops::Range;

const ZWSP: char = '\u{200B}';

struct Piece<'a> {
    range: Range<usize>,
    kind: &'a MarkKind,
    order: usize,
}

/// Split marks so every pair of pieces is either disjoint or nested.
fn pieces(r: &Rich) -> Vec<Piece<'_>> {
    let mut order: Vec<usize> = (0..r.marks.len())
        .filter(|&m| !r.marks[m].range.is_empty())
        .collect();
    order.sort_by_key(|&m| {
        (
            r.marks[m].range.start,
            std::cmp::Reverse(r.marks[m].range.end),
            m,
        )
    });
    let mut next = order.into_iter().peekable();
    let mut stack: Vec<(usize, usize)> = Vec::new(); // (mark, piece start)
    let mut out = Vec::new();
    let mut boundaries: Vec<usize> = r
        .marks
        .iter()
        .flat_map(|m| [m.range.start, m.range.end])
        .collect();
    boundaries.sort_unstable();
    boundaries.dedup();
    for p in boundaries {
        if let Some(lowest) = stack.iter().position(|&(m, _)| r.marks[m].range.end == p) {
            let popped: Vec<_> = stack.drain(lowest..).collect();
            for &(m, start) in popped.iter().rev() {
                out.push(Piece {
                    range: start..p,
                    kind: &r.marks[m].kind,
                    order: m,
                });
            }
            for (m, _) in popped {
                if r.marks[m].range.end > p {
                    stack.push((m, p));
                }
            }
        }
        while let Some(&m) = next.peek() {
            if r.marks[m].range.start != p {
                break;
            }
            stack.push((m, p));
            next.next();
        }
    }
    let key = |p: &Piece| (p.range.start, std::cmp::Reverse(p.range.end), p.order);
    out.sort_by_key(key);
    trim_edges(r, &mut out);
    out.retain(|p| !p.range.is_empty());
    out.sort_by_key(key);
    out
}

/// Whitespace at the edge of emphasis moves outside its delimiters, unless a link written inside it stands between.
fn trim_edges(r: &Rich, pieces: &mut [Piece]) {
    let link = |p: &Piece| matches!(p.kind, MarkKind::Link(_));
    for i in 0..pieces.len() {
        let p = pieces[i].range.clone();
        if pieces[i].kind.delimiter().is_none() {
            continue;
        }
        let inner = &pieces[i + 1..];
        let opens_link = inner.iter().any(|q| link(q) && q.range.start == p.start);
        let closes_link = inner
            .iter()
            .any(|q| link(q) && q.range.end == p.end && q.range.start >= p.start);
        let body = &r.text[p.clone()];
        let lead = match opens_link {
            true => 0,
            false => body.len() - body.trim_start_matches(is_ws).len(),
        };
        let trail = match closes_link {
            true => 0,
            false => body.len() - body.trim_end_matches(is_ws).len(),
        };
        pieces[i].range = if lead == body.len() {
            p.start..p.start
        } else {
            p.start + lead..p.end - trail
        };
    }
}

pub fn atom(a: &Atom) -> String {
    if let Some(s) = &a.source {
        return s.clone();
    }
    match &a.kind {
        AtomKind::Timestamp(t) => crate::time::write(t),
        AtomKind::Link(target) => format!("[[{target}]]"),
        AtomKind::Math { tex, delim } => match delim {
            MathDelim::Dollar => format!("${tex}$"),
            MathDelim::DoubleDollar => format!("$${tex}$$"),
            MathDelim::Paren => format!("\\({tex}\\)"),
            MathDelim::Bracket => format!("\\[{tex}\\]"),
            MathDelim::Command => tex.clone(),
        },
        AtomKind::Entity(name) if name.starts_with('_') => format!("\\{name}"),
        AtomKind::Entity(name) => format!("\\{name}{{}}"),
        AtomKind::FootnoteRef(inner) | AtomKind::Cookie(inner) => format!("[{inner}]"),
    }
}

/// Is `written` an entity that a following letter or `{}` would change, as `\alpha`?
fn ends_open(a: &Atom, written: &str) -> bool {
    matches!(&a.kind, AtomKind::Entity(name) if !name.starts_with('_')) && !written.ends_with("{}")
}

/// `s` with `{}` after each open entity ending at `ends` that a letter or `{}` follows.
fn close_entities(mut s: String, ends: &[usize]) -> String {
    for &end in ends.iter().rev() {
        let after = &s[end..];
        if after.starts_with(char::is_alphabetic) || after.starts_with("{}") {
            s.insert_str(end, "{}");
        }
    }
    s
}

#[derive(PartialEq)]
enum Last {
    Text,
    Opened,
    ClosedEmphasis,
}

struct Out {
    s: String,
    last: Last,
}

impl Out {
    /// Emit `first` as the next visible character, separating it from a
    /// preceding emphasis close if Org would not see the close otherwise.
    fn before(&mut self, first: Option<char>) -> bool {
        let separate = self.last == Last::ClosedEmphasis && first.is_some_and(needs_separator);
        if separate {
            self.s.push(ZWSP);
        }
        separate
    }

    fn open(&mut self, kind: &MarkKind) {
        match kind {
            MarkKind::Link(target) => {
                self.before(Some('['));
                self.s.push_str(&format!("[[{target}]["));
            }
            MarkKind::Url => return,
            k => {
                let d = k.delimiter().unwrap_or('*');
                let separated = self.before(Some(d));
                let prev = self.s.chars().next_back();
                if !separated
                    && self.last != Last::Opened
                    && prev.is_some_and(needs_separator_after)
                {
                    self.s.push(ZWSP);
                }
                self.s.push(d);
            }
        }
        self.last = Last::Opened;
    }

    fn close(&mut self, kind: &MarkKind) {
        match kind {
            MarkKind::Link(_) => {
                self.s.push_str("]]");
                self.last = Last::Text;
            }
            MarkKind::Url => {}
            k => {
                self.s.push(k.delimiter().unwrap_or('*'));
                self.last = Last::ClosedEmphasis;
            }
        }
    }

    fn text(&mut self, t: &str) {
        self.before(t.chars().next());
        self.s.push_str(t);
        self.last = Last::Text;
    }
}

pub fn rich(r: &Rich) -> String {
    let pieces = pieces(r);
    let mut out = Out {
        s: String::new(),
        last: Last::Text,
    };
    let mut stack: Vec<usize> = Vec::new();
    let mut next = 0;
    let mut atoms = r.atoms.iter();
    let mut open_entities = Vec::new();
    let mut offsets: Vec<usize> = r.text.char_indices().map(|(i, _)| i).collect();
    offsets.push(r.text.len());
    for &p in &offsets {
        while let Some(&top) = stack.last() {
            if pieces[top].range.end != p {
                break;
            }
            out.close(pieces[top].kind);
            stack.pop();
        }
        while next < pieces.len() && pieces[next].range.start == p {
            out.open(pieces[next].kind);
            stack.push(next);
            next += 1;
        }
        match r.text[p..].chars().next() {
            Some(ATOM) => {
                if let Some(a) = atoms.next() {
                    let written = atom(a);
                    out.text(&written);
                    if ends_open(a, &written) {
                        open_entities.push(out.s.len());
                    }
                }
            }
            Some(c) => out.text(c.encode_utf8(&mut [0; 4])),
            None => {}
        }
    }
    close_entities(out.s, &open_entities)
}
