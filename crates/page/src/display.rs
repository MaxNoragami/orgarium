//! Display text for a block: atoms expanded to their labels, with offset
//! mapping between model text and display text.
use folio_doc::{ATOM, Atom, AtomKind, Rich};
use std::ops::Range;

/// What an atom shows on the page.
pub fn label(a: &Atom) -> String {
    match &a.kind {
        AtomKind::Entity(name) => folio_org::entity(name)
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
        AtomKind::Timestamp(_) => folio_org::write_inline(&Rich {
            text: ATOM.into(),
            marks: vec![],
            atoms: vec![a.clone()],
        })
        .trim_matches(['<', '>', '[', ']'])
        .to_owned(),
    }
}

#[derive(Clone, Debug, Default)]
pub struct Display {
    pub text: String,
    /// For each atom: model offset, display range of its label.
    pub atoms: Vec<(usize, Range<usize>)>,
}

impl Display {
    pub fn build(r: &Rich) -> Self {
        let mut text = String::with_capacity(r.text.len());
        let mut atoms = Vec::new();
        let mut labels = r.atoms.iter();
        for (i, c) in r.text.char_indices() {
            if c == ATOM {
                let l = labels.next().map(label).unwrap_or_default();
                let l = if l.is_empty() {
                    "·".to_owned()
                } else {
                    l.replace('\n', " ")
                };
                let start = text.len();
                text.push_str(&l);
                atoms.push((i, start..text.len()));
            } else {
                text.push(c);
            }
        }
        Self { text, atoms }
    }

    pub fn to_display(&self, model: usize) -> usize {
        let mut shift: isize = 0;
        for (m, d) in &self.atoms {
            if *m >= model {
                break;
            }
            shift += d.len() as isize - ATOM.len_utf8() as isize;
        }
        (model as isize + shift) as usize
    }

    /// Model offset for a display offset; inside an atom label, snaps to
    /// the nearer edge.
    pub fn to_model(&self, display: usize) -> usize {
        let mut shift: isize = 0;
        for (m, d) in &self.atoms {
            if display < d.start {
                break;
            }
            if display < d.end {
                let after = display - d.start > d.len() / 2;
                return if after { m + ATOM.len_utf8() } else { *m };
            }
            shift += d.len() as isize - ATOM.len_utf8() as isize;
        }
        (display as isize - shift) as usize
    }

    pub fn range_to_display(&self, r: Range<usize>) -> Range<usize> {
        self.to_display(r.start)..self.to_display(r.end)
    }

    /// Display range of the atom at model offset `m`, if any.
    pub fn atom_at(&self, m: usize) -> Option<Range<usize>> {
        self.atoms
            .iter()
            .find(|(a, _)| *a == m)
            .map(|(_, d)| d.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_through_atoms() {
        let r = folio_org::parse_inline("a \\alpha b <2025-01-06 Mon> c");
        let d = Display::build(&r);
        assert_eq!(d.text, "a α b 2025-01-06 Mon c");
        let after_ts = r.text.find(" c").unwrap();
        assert_eq!(d.to_display(after_ts), d.text.find(" c").unwrap());
        assert_eq!(d.to_model(d.text.find(" c").unwrap()), after_ts);
        let ts_start = d.text.find("2025").unwrap();
        assert_eq!(d.to_model(ts_start + 2), r.text.find("b ").unwrap() + 2);
    }
}
