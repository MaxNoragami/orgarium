//! Org links and unfinished link queries, located in the note's source.
use crate::TextEditor;
use crate::undo::Group;
use org_model::{AtomKind, MarkKind};
use org_syntax::spans::{Span, SpanKind, spans};
use std::ops::Range;

pub struct Link {
    pub range: Range<usize>,
    pub target: String,
    pub label: Option<Range<usize>>,
    pub plain: bool,
}

impl TextEditor {
    /// The inline link touching the byte offset.
    pub fn link_at(&self, at: usize) -> Option<Link> {
        let r = self.note.inline_source(self.note.block_at(at)?)?;
        if at < r.start || at > r.end {
            return None;
        }
        let text = &self.text()[r.clone()];
        if !text.contains(':') && !text.contains("[[") {
            return None;
        }
        find_link(spans(text), r.start, at - r.start, text)
    }

    /// The unfinished `[[` query ending at the caret, outside literal text and existing links.
    pub fn link_query(&self) -> Option<Range<usize>> {
        let at = self.sel.head;
        if !self.sel.is_empty() {
            return None;
        }
        let r = self.note.inline_source(self.note.block_at(at)?)?;
        let before = self.text().get(r.start..at.min(r.end))?;
        if at > r.end {
            return None;
        }
        let line = before.rsplit('\n').next()?;
        let start = line.rfind("[[")?;
        let query = &line[start + 2..];
        if query.len() > 80 || query.contains(']') {
            return None;
        }
        let open = before.len() - line.len() + start;
        (!inside_object(&spans(&self.text()[r.clone()]), open)).then_some(r.start + open..at)
    }

    /// Retarget the link at the caret or wrap the selection as its label.
    pub fn set_link(&mut self, target: &str) {
        let sel = self.sel.range();
        if sel.is_empty()
            && let Some(link) = self.link_at(sel.start)
        {
            let label = link.label.map(|r| self.text()[r].to_owned());
            if link.plain && valid_target(target.trim()) {
                self.replace_text(link.range, target.trim(), Group::Other);
            } else {
                self.insert_link(link.range, target, label.as_deref().unwrap_or_default());
            }
            return;
        }
        let Some(inline) = self
            .note
            .block_at(sel.start)
            .and_then(|i| self.note.inline_source(i))
            .or_else(|| {
                self.text()
                    .trim()
                    .is_empty()
                    .then_some(0..self.text().len())
            })
        else {
            return;
        };
        if inline.start <= sel.start && sel.end <= inline.end {
            let label = self.text()[sel.clone()].to_owned();
            self.insert_link(sel, target, &label);
        }
    }

    /// Replace a query or selection with an Org link.
    pub fn insert_link(&mut self, range: Range<usize>, target: &str, label: &str) {
        let target = target.trim();
        if !valid_target(target)
            || label.contains("]]")
            || label.ends_with(']')
            || label.contains('\n')
        {
            return;
        }
        let source = if label.is_empty() {
            format!("[[{target}]]")
        } else {
            format!("[[{target}][{label}]]")
        };
        self.replace_text(range, &source, Group::Other);
    }

    /// Drop the link syntax, leaving its description or target as text.
    pub fn remove_link(&mut self) {
        if let Some(link) = self.link_at(self.sel.head).filter(|l| !l.plain) {
            let text = link
                .label
                .map_or(link.target, |r| self.text()[r].to_owned());
            self.replace_text(link.range, &text, Group::Other);
        }
    }
}

fn valid_target(target: &str) -> bool {
    !target.is_empty() && !target.contains(['[', ']', '\n', '\r'])
}

fn inside_object(spans: &[Span], at: usize) -> bool {
    spans
        .iter()
        .filter(|s| s.range.contains(&at))
        .any(|s| match &s.kind {
            SpanKind::Atom(_) => true,
            SpanKind::Mark { kind, children, .. } => {
                kind.literal() || matches!(kind, MarkKind::Link(_)) || inside_object(children, at)
            }
        })
}

fn find_link(spans: Vec<Span>, base: usize, at: usize, text: &str) -> Option<Link> {
    spans
        .into_iter()
        .filter(|s| s.range.start <= at && at <= s.range.end)
        .filter_map(|s| {
            let absolute = |r: Range<usize>| base + r.start..base + r.end;
            let range = absolute(s.range.clone());
            let (target, label, plain) = match s.kind {
                SpanKind::Atom(AtomKind::Link(target)) => (target, None, false),
                SpanKind::Mark {
                    kind: MarkKind::Link(target),
                    inner,
                    ..
                } => (target, Some(absolute(inner)), false),
                SpanKind::Mark {
                    kind: MarkKind::Url,
                    ..
                } => (text[s.range].to_owned(), None, true),
                SpanKind::Mark { children, .. } => return find_link(children, base, at, text),
                _ => return None,
            };
            Some(Link {
                range,
                target,
                label,
                plain,
            })
        })
        .min_by_key(|link| (link.range.end == base + at, link.range.len()))
}
