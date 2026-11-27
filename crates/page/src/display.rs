//! Display text for a block: atoms expanded to their labels, with offset
//! mapping between model text and display text.
use org_model::{ATOM, Atom, AtomKind, MarkKind, Rich};
use std::ops::Range;

/// What an atom shows on the page.
pub fn label(a: &Atom) -> String {
    match &a.kind {
        AtomKind::Entity(name) => org_syntax::entity(name)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("\\{name}")),
        AtomKind::Link(target) => target
            .strip_prefix("id:")
            .or_else(|| target.strip_prefix("file:"))
            .unwrap_or(target)
            .to_owned(),
        AtomKind::Math { tex, .. } => tex.trim().to_owned(),
        AtomKind::FootnoteRef(inner) => inner.trim_start_matches("fn:").to_owned(),
        AtomKind::Cookie(inner) => inner.clone(),
        AtomKind::Timestamp(t) => crate::dates::label(t, chrono::Local::now().date_naive()),
    }
}

/// Something shown that isn't model text one-to-one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Insert {
    /// Model offset.
    pub at: usize,
    /// Display range.
    pub range: Range<usize>,
    /// An atom replaces one model character; a ghost delimiter takes none.
    pub atom: bool,
    /// For ghosts: the mark and whether this is its closing delimiter.
    pub mark: Option<(MarkKind, bool)>,
}

impl Insert {
    fn model_len(&self) -> usize {
        if self.atom { ATOM.len_utf8() } else { 0 }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Display {
    pub text: String,
    /// Atoms and ghosts, in display order.
    pub inserts: Vec<Insert>,
}

impl Display {
    pub fn build(r: &Rich) -> Self {
        Self::with_reveal(r, None)
    }

    /// Display text; with `reveal`, the Org delimiters of emphasis marks
    /// touching that model offset are shown as ghosts.
    pub fn with_reveal(r: &Rich, reveal: Option<usize>) -> Self {
        let marks: Vec<(&Range<usize>, &MarkKind)> = r
            .marks
            .iter()
            .filter(|m| m.kind.delimiter().is_some())
            .map(|m| (&m.range, &m.kind))
            .filter(|(range, _)| reveal.is_some_and(|c| range.start <= c && c <= range.end))
            .collect();
        let mut out = Self {
            text: String::with_capacity(r.text.len() + 8),
            inserts: Vec::new(),
        };
        let mut labels = r.atoms.iter();
        let ghosts = |out: &mut Self, at: usize| {
            // Inner marks close first; outer marks open first.
            for (_, kind) in marks.iter().rev().filter(|(range, _)| range.end == at) {
                out.ghost(at, kind, true);
            }
            for (_, kind) in marks.iter().filter(|(range, _)| range.start == at) {
                out.ghost(at, kind, false);
            }
        };
        for (i, c) in r.text.char_indices() {
            ghosts(&mut out, i);
            if c == ATOM {
                let l = labels.next().map(label).unwrap_or_default();
                let l = if l.is_empty() {
                    "·".to_owned()
                } else {
                    l.replace('\n', " ")
                };
                let start = out.text.len();
                out.text.push_str(&l);
                out.inserts.push(Insert {
                    at: i,
                    range: start..out.text.len(),
                    atom: true,
                    mark: None,
                });
            } else {
                out.text.push(c);
            }
        }
        ghosts(&mut out, r.text.len());
        out
    }

    fn ghost(&mut self, at: usize, kind: &MarkKind, closing: bool) {
        let start = self.text.len();
        self.text.push(kind.delimiter().unwrap_or('*'));
        self.inserts.push(Insert {
            at,
            range: start..self.text.len(),
            atom: false,
            mark: Some((kind.clone(), closing)),
        });
    }

    /// Display offset of the caret at `model`, placed among the ghosts there
    /// by the marks typed text would get: past the closing delimiters of
    /// marks it has left, and past the opening ones of marks it has entered.
    pub fn caret(&self, model: usize, typing: &[MarkKind]) -> usize {
        let mut d = self.to_display(model);
        // Ghosts here come as closing delimiters (inner first), then
        // opening ones (outer first). Stop at the first one not crossed.
        for ins in self.inserts.iter().filter(|i| i.at == model && !i.atom) {
            let Some((kind, closing)) = &ins.mark else {
                break;
            };
            let inside = typing.contains(kind);
            if *closing == inside {
                break;
            }
            d = ins.range.end;
        }
        d
    }

    /// Display ranges of ghost delimiters.
    pub fn ghosts(&self) -> impl Iterator<Item = &Range<usize>> {
        self.inserts.iter().filter(|i| !i.atom).map(|i| &i.range)
    }

    /// Display ranges of atom labels with their model offsets.
    pub fn atoms(&self) -> impl Iterator<Item = (usize, &Range<usize>)> {
        self.inserts
            .iter()
            .filter(|i| i.atom)
            .map(|i| (i.at, &i.range))
    }

    /// Display offset of a model offset. Ghosts at the same offset come
    /// after it, so the caret sits inside a mark at its end and outside at
    /// its start, matching which marks typed text gets.
    pub fn to_display(&self, model: usize) -> usize {
        let mut shift: isize = 0;
        for ins in &self.inserts {
            if ins.at >= model {
                break;
            }
            shift += ins.range.len() as isize - ins.model_len() as isize;
        }
        (model as isize + shift) as usize
    }

    /// Model offset for a display offset. Inside an atom label it snaps to
    /// the nearer edge; on a ghost, to the ghost's offset.
    pub fn to_model(&self, display: usize) -> usize {
        let mut shift: isize = 0;
        for ins in &self.inserts {
            if display < ins.range.start {
                break;
            }
            if display < ins.range.end {
                if !ins.atom {
                    return ins.at;
                }
                let after = display - ins.range.start > ins.range.len() / 2;
                return if after {
                    ins.at + ATOM.len_utf8()
                } else {
                    ins.at
                };
            }
            shift += ins.range.len() as isize - ins.model_len() as isize;
        }
        (display as isize - shift) as usize
    }

    pub fn range_to_display(&self, r: Range<usize>) -> Range<usize> {
        self.to_display(r.start)..self.to_display(r.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_through_atoms() {
        let r = org_syntax::parse_inline("a \\alpha b <2019-01-06 Sun> c");
        let d = Display::build(&r);
        assert_eq!(d.text, "a α b Sun 6 Jan 2019 c");
        let after_ts = r.text.find(" c").unwrap();
        assert_eq!(d.to_display(after_ts), d.text.find(" c").unwrap());
        assert_eq!(d.to_model(d.text.find(" c").unwrap()), after_ts);
        let ts_start = d.text.find("Sun 6").unwrap();
        assert_eq!(d.to_model(ts_start + 2), r.text.find("b ").unwrap() + 2);
    }

    #[test]
    fn ghosts_show_delimiters_at_the_caret() {
        let r = org_syntax::parse_inline("a */bc/* d *e*");
        assert_eq!(Display::with_reveal(&r, None).text, "a bc d e");
        let d = Display::with_reveal(&r, Some(3));
        assert_eq!(d.text, "a */bc/* d e");
        // Caret at the end of "bc" sits before the closing delimiters.
        assert_eq!(d.to_display(4), 6);
        // Caret at the start sits before the opening delimiters.
        assert_eq!(d.to_display(2), 2);
        assert_eq!(d.to_display(5), 9);
        assert_eq!(d.to_model(1 + d.text.find("/b").unwrap()), 2);
        // Having left italic (still bold), the caret sits between "/" and "*".
        assert_eq!(d.caret(4, &[MarkKind::Bold]), 7);
        assert_eq!(d.caret(4, &[]), 8);
        // Having entered bold at the start, it sits after "*".
        assert_eq!(d.caret(2, &[MarkKind::Bold]), 3);
    }
}
