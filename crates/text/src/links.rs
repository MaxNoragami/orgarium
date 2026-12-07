//! Org links and unfinished link queries, located in the note's source.
use crate::undo::Group;
use crate::{Selection, TextEditor};
use org_model::{AtomKind, MarkKind};
use org_syntax::spans::{Span, SpanKind, spans};
use std::ops::Range;

/// A link in the note's source: all of it, its target, its label, and whether it is a bare URL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub range: Range<usize>,
    pub target: String,
    pub label: Option<Range<usize>>,
    pub plain: bool,
}

impl Link {
    /// The byte range of the link's target in the note's source: inside `[[…]]` for bracket links, or the whole range for plain URLs.
    pub fn target_range(&self) -> Range<usize> {
        if self.plain {
            self.range.clone()
        } else if let Some(label) = &self.label {
            self.range.start + 2..label.start - 2
        } else {
            self.range.start + 2..self.range.end - 2
        }
    }
}

/// What Ctrl+K changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkEdit {
    /// The target of this link.
    Retarget(Link),
    /// This range, which becomes a new link's label (or empty brackets when empty).
    Wrap(Range<usize>),
}

/// An in-progress link target query at the caret or selection: either an unclosed `[[query` or the target inside `[[…]]` / `[[…][label]]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkQuery {
    /// Byte offset of the opening `[[` (anchor for the suggestion list and dismissal key).
    pub start: usize,
    /// Byte range of the query text typed so far.
    pub query: Range<usize>,
    /// What accepting a note suggestion replaces.
    pub kind: LinkQueryKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkQueryKind {
    /// Unclosed `[[query` covering this range.
    Open(Range<usize>),
    /// Inside `[[target]]` or `[[target][label]]` (including empty `[[]]` and `[[][label]]`).
    Target {
        /// Byte range of the target text inside `[[…]]`.
        target: Range<usize>,
        /// Byte offset right after the closing `]]`.
        link_end: usize,
        /// Whether the link already has a `[label]` to keep.
        has_label: bool,
    },
}

impl TextEditor {
    /// The links in the inline text of the block at `at`.
    fn links_near(&self, at: usize) -> Vec<Link> {
        let Some(r) = self
            .note
            .block_holding(at)
            .and_then(|i| self.note.inline_source(i))
        else {
            return Vec::new();
        };
        let text = &self.text()[r.clone()];
        let mut out = Vec::new();
        if text.contains(':') || text.contains("[[") {
            collect(spans(text), r.start, text, &mut out);
        }
        out
    }

    /// The inline link touching the byte offset: the innermost, preferring one that does not end there.
    pub fn link_at(&self, at: usize) -> Option<Link> {
        self.links_near(at)
            .into_iter()
            .filter(|l| l.range.start <= at && at <= l.range.end)
            .min_by_key(|l| (l.range.end == at, l.range.len()))
    }

    /// What Ctrl+K does here; nothing when the selection overlaps link syntax, spans lines, or leaves the block's text.
    pub fn link_edit(&self) -> Option<LinkEdit> {
        let sel = self.sel.range();
        if sel.is_empty()
            && let Some(link) = self.link_at(sel.start)
        {
            return Some(LinkEdit::Retarget(link));
        }
        let mut overlapping = self
            .links_near(sel.start)
            .into_iter()
            .filter(|l| l.range.start < sel.end && sel.start < l.range.end);
        if let Some(link) = overlapping.next() {
            let within_label = link
                .label
                .as_ref()
                .is_some_and(|r| r.start <= sel.start && sel.end <= r.end);
            let target = link.target_range();
            let within_target = target.start <= sel.start && sel.end <= target.end;
            return (within_label || within_target || link.range == sel)
                .then_some(LinkEdit::Retarget(link));
        }
        let inline = match self.note.block_holding(sel.start) {
            Some(i) => self.note.inline_source(i)?,
            None if self.text().trim().is_empty() => 0..self.text().len(),
            None => return None,
        };
        let fits = inline.start <= sel.start
            && sel.end <= inline.end
            && !self.text()[sel.clone()].contains(['\n', '\r']);
        fits.then_some(LinkEdit::Wrap(sel))
    }

    /// Whether the caret is empty inside empty link brackets `[[|]]` or `[[|][label]]`.
    pub fn in_empty_link(&self) -> bool {
        if !self.sel.is_empty() {
            return false;
        }
        let at = self.sel.head;
        let Some(r) = self
            .note
            .block_holding(at)
            .and_then(|i| self.note.inline_source(i))
        else {
            return false;
        };
        self.empty_bracket_query(at, &r).is_some()
    }

    /// Select `link`'s target range in place.
    pub fn select_link_target(&mut self, link: &Link) {
        let target = link.target_range();
        self.set_selection(Selection {
            anchor: target.start,
            head: target.end,
        });
    }

    /// Start editing a link in place: select an existing link's target, or wrap the selection as `[[][label]]` (or `[[]]`) with the caret inside the target brackets.
    pub fn edit_link_in_place(&mut self) -> bool {
        if self.in_empty_link() {
            return true;
        }
        let Some(edit) = self.link_edit() else {
            return false;
        };
        match edit {
            LinkEdit::Retarget(link) => self.select_link_target(&link),
            LinkEdit::Wrap(sel) => {
                let source = if sel.is_empty() {
                    "[[]]".to_owned()
                } else {
                    format!("[[][{}]]", description(&self.text()[sel.clone()]))
                };
                let caret = sel.start + 2;
                self.replace_text(sel, &source, Group::Other);
                self.sel = Selection::caret(caret);
            }
        }
        true
    }

    /// The link target being typed or edited at the caret or selection: a bracket link's target, empty brackets `[[|]]` / `[[|][label]]`, or an unclosed `[[query`.
    pub fn link_query(&self) -> Option<LinkQuery> {
        let sel = self.sel.range();
        let r = self
            .note
            .inline_source(self.note.block_holding(sel.start)?)?;
        if sel.end > r.end {
            return None;
        }
        if let Some(q) = self.bracket_target_query(&sel, &r) {
            return Some(q);
        }
        if !sel.is_empty() {
            return None;
        }
        self.open_link_query(sel.start, &r)
    }

    fn bracket_target_query(&self, sel: &Range<usize>, r: &Range<usize>) -> Option<LinkQuery> {
        if let Some(link) = self
            .links_near(sel.start)
            .into_iter()
            .filter(|l| !l.plain)
            .find(|l| {
                let t = l.target_range();
                t.start <= sel.start && sel.end <= t.end
            })
        {
            let target = link.target_range();
            let text = &self.text()[target.clone()];
            if text.len() > 80 || text.contains(['\n', '\r', ':']) {
                return None;
            }
            return Some(LinkQuery {
                start: link.range.start,
                query: target.clone(),
                kind: LinkQueryKind::Target {
                    target,
                    link_end: link.range.end,
                    has_label: link.label.is_some(),
                },
            });
        }
        if sel.is_empty() {
            return self.empty_bracket_query(sel.start, r);
        }
        None
    }

    fn empty_bracket_query(&self, at: usize, r: &Range<usize>) -> Option<LinkQuery> {
        if at < r.start + 2 || at > r.end || !self.text()[r.start..at].ends_with("[[") {
            return None;
        }
        let open = at - 2;
        if inside_object(&spans(&self.text()[r.clone()]), open - r.start) {
            return None;
        }
        let after = &self.text()[at..r.end];
        if after.starts_with("]]") {
            return Some(LinkQuery {
                start: open,
                query: at..at,
                kind: LinkQueryKind::Target {
                    target: at..at,
                    link_end: at + 2,
                    has_label: false,
                },
            });
        }
        let rest = after.strip_prefix("][")?;
        let close = rest.find("]]")?;
        (close > 0).then(|| LinkQuery {
            start: open,
            query: at..at,
            kind: LinkQueryKind::Target {
                target: at..at,
                link_end: at + 2 + close + 2,
                has_label: true,
            },
        })
    }

    fn open_link_query(&self, at: usize, r: &Range<usize>) -> Option<LinkQuery> {
        let before = self.text().get(r.start..at.min(r.end))?;
        let line = before.rsplit('\n').next()?;
        let start = line.rfind("[[")?;
        let query = &line[start + 2..];
        if query.len() > 80 || query.contains(']') {
            return None;
        }
        let open = before.len() - line.len() + start;
        (!inside_object(&spans(&self.text()[r.clone()]), open)).then(|| {
            let abs = r.start + open;
            LinkQuery {
                start: abs,
                query: abs + 2..at,
                kind: LinkQueryKind::Open(abs..at),
            }
        })
    }

    /// Accept a note suggestion for `query`: replace an unclosed `[[query` or unlabelled `[[target]]` with `[[target][title]]`, or replace only the target of `[[target][label]]` keeping its label.
    pub fn complete_link(&mut self, query: &LinkQuery, target: &str, title: &str) {
        let target = target.trim();
        if !valid_target(target) {
            return;
        }
        match &query.kind {
            LinkQueryKind::Open(range) => self.insert_link(range.clone(), target, title),
            LinkQueryKind::Target {
                link_end,
                has_label: false,
                ..
            } => self.insert_link(query.start..*link_end, target, title),
            LinkQueryKind::Target {
                target: range,
                link_end,
                has_label: true,
            } => {
                let escaped = org_syntax::escape_link(target);
                let end = *link_end - range.len() + escaped.len();
                self.replace_text(range.clone(), &escaped, Group::Other);
                self.sel = Selection::caret(end);
            }
        }
    }

    /// Replace a query or selection with an Org link, its target escaped as `org-link-make-string` escapes it; an empty target or a label over lines is refused.
    pub fn insert_link(&mut self, range: Range<usize>, target: &str, label: &str) {
        let target = target.trim();
        if !valid_target(target) || label.contains('\n') {
            return;
        }
        let source = if label.is_empty() {
            format!("[[{}]]", org_syntax::escape_link(target))
        } else {
            format!(
                "[[{}][{}]]",
                org_syntax::escape_link(target),
                description(label)
            )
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

    /// Drop `link`'s syntax without moving the caret to it, leaving its description or target as text.
    pub fn remove_link_at(&mut self, link: &Link) {
        if link.plain {
            return;
        }
        let text = link
            .label
            .clone()
            .map_or_else(|| link.target.clone(), |r| self.text()[r].to_owned());
        self.apply_edits(&[(link.range.clone(), text)]);
    }
}

/// `label` as a link description: a zero-width space between two `]` and after a final one, so no `]]` ends the link early. This is what `org-link-make-string` writes, except that it leaves a `]]` in a run of three.
pub(crate) fn description(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    for c in label.chars() {
        if c == ']' && out.ends_with(']') {
            out.push('\u{200B}');
        }
        out.push(c);
    }
    if out.ends_with(']') {
        out.push('\u{200B}');
    }
    out
}

/// Whether `target` can stand in a link: not empty, and on one line. Brackets are escaped when it is written.
pub fn valid_target(target: &str) -> bool {
    !target.trim().is_empty() && !target.contains(['\n', '\r'])
}

fn inside_object(spans: &[Span], at: usize) -> bool {
    spans
        .iter()
        .filter(|s| s.range.contains(&at))
        .any(|s| match &s.kind {
            SpanKind::Atom(_) | SpanKind::Opaque(_) => true,
            SpanKind::Mark { kind, children, .. } => {
                kind.literal() || matches!(kind, MarkKind::Link(_)) || inside_object(children, at)
            }
        })
}

/// Every link in `spans`, offsets moved by `base`, looking inside emphasis but not inside links.
pub(crate) fn collect(spans: Vec<Span>, base: usize, text: &str, out: &mut Vec<Link>) {
    let absolute = |r: Range<usize>| base + r.start..base + r.end;
    for s in spans {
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
            SpanKind::Mark { children, .. } => {
                collect(children, base, text, out);
                continue;
            }
            SpanKind::Atom(_) | SpanKind::Opaque(_) => continue,
        };
        out.push(Link {
            range,
            target,
            label,
            plain,
        });
    }
}
