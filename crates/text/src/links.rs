//! Org links and unfinished link queries, located in the note's source.
use crate::TextEditor;
use crate::undo::Group;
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

/// Any edit since the draft was taken makes it stale, even one that leaves the same bytes in place.
#[derive(Clone)]
pub struct LinkDraft {
    pub edit: LinkEdit,
    pub was: String,
    revision: u64,
}

/// What Ctrl+K changes.
#[derive(Clone)]
pub enum LinkEdit {
    /// The target of this link.
    Retarget(Link),
    /// This range, which becomes a new link's label.
    Wrap(Range<usize>),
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

    /// What Ctrl+K does here; nothing when the selection overlaps link syntax or leaves the block's text.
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
            let label = link.label.as_ref();
            let within = label.is_some_and(|r| r.start <= sel.start && sel.end <= r.end);
            return (within || link.range == sel).then_some(LinkEdit::Retarget(link));
        }
        let inline = match self.note.block_holding(sel.start) {
            Some(i) => self.note.inline_source(i)?,
            None if self.text().trim().is_empty() => 0..self.text().len(),
            None => return None,
        };
        (inline.start <= sel.start && sel.end <= inline.end).then_some(LinkEdit::Wrap(sel))
    }

    /// The unfinished `[[` query ending at the caret, outside literal text and existing links.
    pub fn link_query(&self) -> Option<Range<usize>> {
        let at = self.sel.head;
        if !self.sel.is_empty() {
            return None;
        }
        let r = self.note.inline_source(self.note.block_holding(at)?)?;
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

    /// Do [`Self::link_edit`] with `target`: retarget the link, or wrap the selection as a new link's label.
    pub fn set_link(&mut self, target: &str) {
        if let Some(draft) = self.link_draft() {
            self.apply_link(&draft, target, None);
        }
    }

    /// A draft that retargets `link`, checked against the current revision.
    pub fn link_draft_for(&self, link: Link) -> LinkDraft {
        let was = self.text()[link.range.clone()].to_owned();
        let revision = self.note.revision();
        LinkDraft {
            edit: LinkEdit::Retarget(link),
            was,
            revision,
        }
    }

    /// What Ctrl+K changes, held with the text it covers now, so a later edit can check that nothing changed under it.
    pub fn link_draft(&self) -> Option<LinkDraft> {
        let edit = self.link_edit()?;
        let range = match &edit {
            LinkEdit::Retarget(link) => link.range.clone(),
            LinkEdit::Wrap(sel) => sel.clone(),
        };
        let was = self.text()[range].to_owned();
        let revision = self.note.revision();
        Some(LinkDraft {
            edit,
            was,
            revision,
        })
    }

    /// Give `draft` the target `target`. A plain address stays plain when `target` reads back as one and no note's `title` came with it; otherwise it becomes a bracket link labelled with `title` or its old text. False when the draft is stale.
    pub fn apply_link(&mut self, draft: &LinkDraft, target: &str, title: Option<&str>) -> bool {
        let target = target.trim();
        let range = match &draft.edit {
            LinkEdit::Retarget(link) => link.range.clone(),
            LinkEdit::Wrap(sel) => sel.clone(),
        };
        if self.note.revision() != draft.revision || !valid_target(target) {
            return false;
        }
        match &draft.edit {
            LinkEdit::Retarget(link) if link.plain && title.is_none() && plain_link(target) => {
                self.replace_text(range, target, Group::Other);
            }
            LinkEdit::Retarget(link) if link.plain => {
                let label = title.unwrap_or(&draft.was).to_owned();
                self.insert_link(range, target, &label);
            }
            LinkEdit::Retarget(link) => {
                let label = (link.label.clone()).map(|r| self.text()[r].to_owned());
                let label = label.as_deref().or(title).unwrap_or_default().to_owned();
                self.insert_link(range, target, &label);
            }
            LinkEdit::Wrap(_) => {
                let label = draft.was.clone();
                self.insert_link(range, target, &label);
            }
        }
        true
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

/// Whether `target`, written alone, reads back as one plain link that is all of it.
fn plain_link(target: &str) -> bool {
    matches!(
        spans(target).as_slice(),
        [Span { range, kind: SpanKind::Mark { kind: MarkKind::Url, .. } }] if *range == (0..target.len())
    )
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
