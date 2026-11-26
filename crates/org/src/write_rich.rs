//! Writing rich text as Org inline markup.
//!
//! Marks may overlap or touch whitespace after editing. Writing happens in
//! two passes: split marks into well-nested pieces, then emit delimiters,
//! moving edge whitespace outside and inserting a zero-width space wherever
//! Org would otherwise not recognize a delimiter (e.g. inside a word).
use crate::inline::{POST, PRE, is_ws};
use folio_doc::{ATOM, Atom, AtomKind, MarkKind, MathDelim, Rich};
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
    // Whitespace at the edge of emphasis moves outside the delimiters.
    for piece in &mut out {
        if piece.kind.delimiter().is_none() {
            continue;
        }
        let body = &r.text[piece.range.clone()];
        let lead = body.len() - body.trim_start_matches(is_ws).len();
        let trail = body.len() - body.trim_end_matches(is_ws).len();
        piece.range = if lead == body.len() {
            piece.range.start..piece.range.start
        } else {
            piece.range.start + lead..piece.range.end - trail
        };
    }
    out.retain(|p| !p.range.is_empty());
    out.sort_by_key(|p| (p.range.start, std::cmp::Reverse(p.range.end), p.order));
    out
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
        AtomKind::Entity(name) => format!("\\{name}"),
        AtomKind::FootnoteRef(inner) | AtomKind::Cookie(inner) => format!("[{inner}]"),
    }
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
    fn before(&mut self, first: Option<char>) {
        if self.last == Last::ClosedEmphasis
            && let Some(c) = first
            && !is_ws(c)
            && !POST.contains(c)
        {
            self.s.push(ZWSP);
        }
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
                self.before(Some(d));
                let prev = self.s.chars().next_back();
                let free =
                    self.last == Last::Opened || prev.is_none_or(|p| is_ws(p) || PRE.contains(p));
                if !free {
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
                    out.text(&atom(a));
                }
            }
            Some(c) => out.text(c.encode_utf8(&mut [0; 4])),
            None => {}
        }
    }
    out.s
}
