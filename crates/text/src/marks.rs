//! Emphasis mark edges: typing at an outer edge stays inside the mark when
//! Org's border rules would break it outside, and deleting the last character
//! inside a mark removes its empty delimiters.
use crate::Note;
use crate::edit::{Selection, TextEditor, Unit};
use crate::undo::Group;
use org_syntax::spans::{Span, SpanKind, spans};
use std::ops::Range;

/// Org's emphasis border characters (`org-element.el`), matching `org-syntax`.
const PRE: &str = "-('\"{";
const POST: &str = "-.,;:!?'\")}\\[";

fn is_ws(c: char) -> bool {
    c.is_whitespace() || c == '\u{200B}'
}

pub(crate) fn is_delim_byte(b: u8) -> bool {
    matches!(b, b'*' | b'/' | b'_' | b'+' | b'~' | b'=')
}

#[derive(Clone, Debug)]
struct MarkSpan {
    range: Range<usize>,
    inner: Range<usize>,
}

fn collect(found: Vec<Span>, base: usize, out: &mut Vec<MarkSpan>) {
    for sp in found {
        if let SpanKind::Mark {
            kind,
            inner,
            children,
        } = sp.kind
        {
            if kind.delimiter().is_some() {
                out.push(MarkSpan {
                    range: base + sp.range.start..base + sp.range.end,
                    inner: base + inner.start..base + inner.end,
                });
            }
            collect(children, base, out);
        }
    }
}

fn marks_in_block(note: &Note, block: usize) -> Vec<MarkSpan> {
    let Some(r) = note.inline_source(block) else {
        return Vec::new();
    };
    let text = &note.text()[r.clone()];
    if !text.bytes().any(is_delim_byte) {
        return Vec::new();
    }
    let mut out = Vec::new();
    collect(spans(text), r.start, &mut out);
    out
}

impl TextEditor {
    /// Record when `type_text` just typed a literal emphasis delimiter outside a
    /// mark so continuing to type (e.g. `/usr/bin`) is not pulled back inside.
    pub(crate) fn note_typed_delim(&mut self, s: &str, redirected: bool) {
        if !redirected && s.as_bytes().last().copied().is_some_and(is_delim_byte) {
            self.typed_delim = Some((self.sel.head, self.note.revision()));
        }
    }

    /// Where `type_text(s)` inserts: at the selection, or stepped inside an
    /// emphasis mark when the caret sits at its outer edge and `s` would break
    /// the mark outside while staying valid inside.
    pub(crate) fn typing_range(&self, s: &str) -> Range<usize> {
        let sel = self.sel.range();
        if !sel.is_empty() || s.is_empty() || s.contains(['\n', '\r']) {
            return sel;
        }
        let at = sel.start;
        let bytes = self.text().as_bytes();
        let after_delim = at
            .checked_sub(1)
            .and_then(|i| bytes.get(i))
            .copied()
            .is_some_and(is_delim_byte);
        let before_delim = bytes.get(at).copied().is_some_and(is_delim_byte);
        if !after_delim && !before_delim {
            return sel;
        }
        let Some(block) = self.note.block_holding(at) else {
            return sel;
        };
        let marks = marks_in_block(&self.note, block);
        let (Some(first), Some(last)) = (s.chars().next(), s.chars().next_back()) else {
            return sel;
        };
        let just_closed = self.typed_delim == Some((at, self.note.revision()));
        if after_delim
            && !just_closed
            && !is_ws(first)
            && !POST.contains(first)
            && !is_ws(last)
            && marks.iter().any(|m| m.range.end == at)
        {
            let mut target = at;
            while let Some(m) = marks.iter().find(|m| m.range.end == target) {
                target = m.inner.end;
            }
            return target..target;
        }
        if before_delim
            && !is_ws(last)
            && !PRE.contains(last)
            && !is_ws(first)
            && marks.iter().any(|m| m.range.start == at)
        {
            let mut target = at;
            while let Some(m) = marks.iter().find(|m| m.range.start == target) {
                target = m.inner.start;
            }
            return target..target;
        }
        sel
    }

    /// Backspace or Delete between the empty delimiter pair `toggle_mark` just
    /// inserted removes both delimiters instead of leaving a lone one.
    pub(crate) fn delete_empty_pair(&mut self, unit: Unit) -> bool {
        if unit != Unit::Grapheme {
            return false;
        }
        let Some((at, delim, rev)) = self.pair else {
            return false;
        };
        let d = delim.len_utf8();
        if rev != self.note.revision() || self.sel != Selection::caret(at + d) {
            return false;
        }
        self.replace_text(at..at + 2 * d, "", Group::Other);
        self.sel = Selection::caret(at);
        true
    }

    /// When `cut` deletes all of an emphasis mark's body while leaving at least
    /// one of its delimiters behind (including `_word` word-deletes), widen
    /// `cut` to remove the whole mark, walking outward through nested marks.
    pub(crate) fn expand_empty_mark(&self, mut cut: Range<usize>) -> Option<Range<usize>> {
        if cut.is_empty() {
            return None;
        }
        let bytes = self.text().as_bytes();
        let touch = |i: usize| {
            bytes.get(i).copied().is_some_and(is_delim_byte)
                || i.checked_sub(1)
                    .and_then(|j| bytes.get(j))
                    .copied()
                    .is_some_and(is_delim_byte)
        };
        if !touch(cut.start) || !touch(cut.end) {
            return None;
        }
        let block = self.note.block_holding(cut.start)?;
        let marks = marks_in_block(&self.note, block);
        let mut expanded = false;
        while let Some(m) = marks.iter().find(|m| {
            m.range.start <= cut.start
                && cut.end <= m.range.end
                && cut.start <= m.inner.start
                && m.inner.end <= cut.end
                && cut != m.range
        }) {
            cut = m.range.clone();
            expanded = true;
        }
        expanded.then_some(cut)
    }
}
