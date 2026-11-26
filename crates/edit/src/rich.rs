//! Edits on rich text: insert, delete, slice, join and mark changes.
use folio_doc::{ATOM, MarkKind, Rich};
use std::ops::Range;

/// Marks that grow when typing at their end.
pub fn inclusive(kind: &MarkKind) -> bool {
    !matches!(kind, MarkKind::Link(_) | MarkKind::Url)
}

/// Marks a character typed at `at` inherits from its neighbours.
pub fn marks_at(r: &Rich, at: usize) -> Vec<MarkKind> {
    let covers = |m: &&folio_doc::Mark| {
        if at == 0 {
            m.range.start == 0 && m.range.end > 0
        } else {
            m.range.start < at && at <= m.range.end
        }
    };
    let mut kinds: Vec<MarkKind> = r
        .marks
        .iter()
        .filter(covers)
        .map(|m| m.kind.clone())
        .filter(inclusive)
        .collect();
    kinds.dedup();
    kinds
}

/// Kinds of marks covering any part of `range`.
pub fn marks_over(r: &Rich, range: Range<usize>) -> Vec<MarkKind> {
    let mut kinds = Vec::new();
    for m in &r.marks {
        let overlaps = m.range.start < range.end.max(range.start + 1) && m.range.end > range.start;
        if overlaps && !kinds.contains(&m.kind) {
            kinds.push(m.kind.clone());
        }
    }
    kinds
}

/// Insert plain text (no atoms) at `at`, giving it exactly `marks`.
pub fn insert(r: &mut Rich, at: usize, text: &str, marks: &[MarkKind]) {
    let text: String = text.chars().filter(|c| *c != ATOM).collect();
    let len = text.len();
    if len == 0 {
        return;
    }
    r.text.insert_str(at, &text);
    let mut split = Vec::new();
    for m in &mut r.marks {
        let inside = m.range.start < at && at < m.range.end;
        if m.range.start >= at {
            m.range.start += len;
        }
        if m.range.end > at {
            m.range.end += len;
        }
        if inside && !marks.contains(&m.kind) {
            split.push(folio_doc::Mark {
                range: at + len..m.range.end,
                kind: m.kind.clone(),
            });
            m.range.end = at;
        }
    }
    r.marks.extend(split);
    for kind in marks {
        let covered = r
            .marks
            .iter()
            .any(|m| &m.kind == kind && m.range.start <= at && m.range.end >= at + len);
        if covered {
            continue;
        }
        if let Some(m) = r
            .marks
            .iter_mut()
            .find(|m| &m.kind == kind && m.range.end == at)
        {
            m.range.end = at + len;
        } else if let Some(m) = r
            .marks
            .iter_mut()
            .find(|m| &m.kind == kind && m.range.start == at + len)
        {
            m.range.start = at;
        } else {
            r.marks.push(folio_doc::Mark {
                range: at..at + len,
                kind: kind.clone(),
            });
        }
    }
    normalize(r);
}

fn atoms_before(r: &Rich, at: usize) -> usize {
    r.text[..at].matches(ATOM).count()
}

/// Insert an atom at `at`. Marks around it grow over it.
pub fn insert_atom(r: &mut Rich, at: usize, atom: folio_doc::Atom) {
    let index = atoms_before(r, at);
    r.text.insert(at, ATOM);
    r.atoms.insert(index, atom);
    let len = ATOM.len_utf8();
    for m in &mut r.marks {
        if m.range.start >= at {
            m.range.start += len;
        }
        if m.range.end > at {
            m.range.end += len;
        }
    }
}

/// Remove `range`, dropping atoms and shrinking marks inside it.
pub fn delete(r: &mut Rich, range: Range<usize>) {
    if range.is_empty() {
        return;
    }
    let first = atoms_before(r, range.start);
    let count = r.text[range.clone()].matches(ATOM).count();
    r.atoms.drain(first..first + count);
    r.text.replace_range(range.clone(), "");
    let len = range.len();
    let map = |p: usize| {
        if p <= range.start {
            p
        } else if p >= range.end {
            p - len
        } else {
            range.start
        }
    };
    for m in &mut r.marks {
        m.range = map(m.range.start)..map(m.range.end);
    }
    normalize(r);
}

/// Copy of `range` with the marks and atoms inside it.
pub fn slice(r: &Rich, range: Range<usize>) -> Rich {
    let first = atoms_before(r, range.start);
    let count = r.text[range.clone()].matches(ATOM).count();
    let mut out = Rich {
        text: r.text[range.clone()].to_owned(),
        marks: r
            .marks
            .iter()
            .filter(|m| m.range.start < range.end && m.range.end > range.start)
            .map(|m| folio_doc::Mark {
                range: m.range.start.max(range.start) - range.start
                    ..m.range.end.min(range.end) - range.start,
                kind: m.kind.clone(),
            })
            .collect(),
        atoms: r.atoms[first..first + count].to_vec(),
    };
    normalize(&mut out);
    out
}

/// Append `b` to `a`.
pub fn append(a: &mut Rich, b: Rich) {
    let shift = a.text.len();
    a.text.push_str(&b.text);
    a.atoms.extend(b.atoms);
    a.marks.extend(b.marks.into_iter().map(|m| folio_doc::Mark {
        range: m.range.start + shift..m.range.end + shift,
        kind: m.kind,
    }));
    normalize(a);
}

/// Does `kind` cover every non-whitespace character of `range`?
pub fn has_mark(r: &Rich, range: Range<usize>, kind: &MarkKind) -> bool {
    let mut any = false;
    for (i, c) in r.text[range.clone()].char_indices() {
        if c.is_whitespace() {
            continue;
        }
        any = true;
        let at = range.start + i;
        if !r
            .marks
            .iter()
            .any(|m| &m.kind == kind && m.range.start <= at && at < m.range.end)
        {
            return false;
        }
    }
    any
}

pub fn add_mark(r: &mut Rich, range: Range<usize>, kind: MarkKind) {
    if range.is_empty() {
        return;
    }
    r.marks.push(folio_doc::Mark { range, kind });
    normalize(r);
}

pub fn remove_mark(r: &mut Rich, range: Range<usize>, kind: &MarkKind) {
    let mut out = Vec::new();
    for m in r.marks.drain(..) {
        if &m.kind != kind || m.range.end <= range.start || m.range.start >= range.end {
            out.push(m);
            continue;
        }
        if m.range.start < range.start {
            out.push(folio_doc::Mark {
                range: m.range.start..range.start,
                kind: m.kind.clone(),
            });
        }
        if m.range.end > range.end {
            out.push(folio_doc::Mark {
                range: range.end..m.range.end,
                kind: m.kind,
            });
        }
    }
    r.marks = out;
    normalize(r);
}

/// Drop empty marks and merge touching or overlapping marks of one kind,
/// keeping outer marks first.
pub fn normalize(r: &mut Rich) {
    r.marks.retain(|m| !m.range.is_empty());
    let mut merged: Vec<folio_doc::Mark> = Vec::new();
    let mut marks = std::mem::take(&mut r.marks);
    marks.sort_by_key(|m| (m.range.start, std::cmp::Reverse(m.range.end)));
    for m in marks {
        let joins = |o: &folio_doc::Mark| {
            o.kind == m.kind
                && o.range.start <= m.range.end
                && m.range.start <= o.range.end
                && !matches!(m.kind, MarkKind::Url)
        };
        if let Some(o) = merged.iter_mut().find(|o| joins(o)) {
            o.range = o.range.start.min(m.range.start)..o.range.end.max(m.range.end);
        } else {
            merged.push(m);
        }
    }
    merged.sort_by_key(|m| (m.range.start, std::cmp::Reverse(m.range.end)));
    r.marks = merged;
}

#[cfg(test)]
mod tests {
    use super::*;
    use folio_doc::Mark;

    fn bold(range: Range<usize>) -> Mark {
        Mark {
            range,
            kind: MarkKind::Bold,
        }
    }

    #[test]
    fn typing_inside_and_at_the_end_of_bold_stays_bold() {
        let mut r = Rich {
            text: "a ripe b".into(),
            marks: vec![bold(2..6)],
            atoms: vec![],
        };
        let at_end = marks_at(&r, 6);
        insert(&mut r, 6, "r", &at_end);
        assert_eq!(r.marks, [bold(2..7)]);
        assert!(marks_at(&r, 2).is_empty());
    }

    #[test]
    fn typing_without_a_mark_splits_it() {
        let mut r = Rich {
            text: "ripe".into(),
            marks: vec![bold(0..4)],
            atoms: vec![],
        };
        insert(&mut r, 2, "X", &[]);
        assert_eq!(r.marks, [bold(0..2), bold(3..5)]);
    }

    #[test]
    fn delete_shrinks_and_slice_keeps_marks() {
        let mut r = Rich {
            text: "a ripe b".into(),
            marks: vec![bold(2..6)],
            atoms: vec![],
        };
        delete(&mut r, 1..3);
        assert_eq!(
            (r.text.as_str(), &r.marks[..]),
            ("aipe b", &[bold(1..4)][..])
        );
        let s = slice(&r, 2..6);
        assert_eq!((s.text.as_str(), &s.marks[..]), ("pe b", &[bold(0..2)][..]));
    }

    #[test]
    fn marks_toggle_off_over_part() {
        let mut r = Rich {
            text: "abcdef".into(),
            marks: vec![bold(0..6)],
            atoms: vec![],
        };
        assert!(has_mark(&r, 1..3, &MarkKind::Bold));
        remove_mark(&mut r, 1..3, &MarkKind::Bold);
        assert_eq!(r.marks, [bold(0..1), bold(3..6)]);
        add_mark(&mut r, 1..3, MarkKind::Bold);
        assert_eq!(r.marks, [bold(0..6)]);
    }
}
