//! Whether the page opens the links the caret is at and no others, read from the parser's spans rather than from the decorations the page draws by.
use gpui::{Entity, VisualTestContext};
use note_page::TextPage;
use org_model::{AtomKind, BlockKind, MarkKind};
use org_syntax::spans::{Span, SpanKind, spans};
use org_text::TextEditor;
use std::ops::Range;

/// Each bracket link in `spans`, at `base`: its range and its label's.
fn links(spans: Vec<Span>, base: usize, out: &mut Vec<(Range<usize>, Option<Range<usize>>)>) {
    for s in spans {
        let at = |r: Range<usize>| base + r.start..base + r.end;
        match s.kind {
            SpanKind::Atom(AtomKind::Link(_)) => out.push((at(s.range), None)),
            SpanKind::Mark {
                kind: MarkKind::Link(_),
                inner,
                ..
            } => out.push((at(s.range), Some(at(inner)))),
            SpanKind::Mark { children, .. } => links(children, base, out),
            SpanKind::Atom(_) | SpanKind::Opaque(_) => {}
        }
    }
}

/// What the page shows wrongly of the links in paragraphs, list items, and headings, with the caret alone at `model`'s head: an open link shows its Org text as written, a closed one does not, and a closed one with a plain label shows the label.
pub(super) fn wrong_reveal(
    view: &Entity<TextPage>,
    cx: &mut VisualTestContext,
    model: &TextEditor,
) -> Option<String> {
    if !model.sel.is_empty() {
        return None;
    }
    let (text, head) = (model.text(), model.sel.head);
    for (_, block, lines) in model.note.blocks() {
        let prose = matches!(
            block.kind,
            BlockKind::Paragraph(_) | BlockKind::ListItem(_) | BlockKind::Heading(_)
        );
        if !prose || !text[lines.clone()].contains("[[") {
            continue;
        }
        let mut found = Vec::new();
        links(spans(&text[lines.clone()]), lines.start, &mut found);
        let shown = view.read_with(cx, |v, _| v.shown_at(lines.start));
        for (range, label) in found {
            let org = &text[range.clone()];
            if org.contains('\n') || text[lines.clone()].matches(org).count() > 1 {
                continue;
            }
            let open = range.start <= head && head <= range.end;
            if shown.contains(org) != open {
                return Some(format!(
                    "the link {org:?} shows open: {}, with the caret at {head}: {shown:?}",
                    !open
                ));
            }
            let plain = label
                .map(|l| &text[l])
                .filter(|l| !l.contains(['*', '/', '_', '+', '=', '~', '[', '\\', '<']));
            if let Some(l) = plain.filter(|l| !open && !shown.contains(*l)) {
                return Some(format!(
                    "the closed link {org:?} does not show its label {l:?}: {shown:?}"
                ));
            }
        }
    }
    None
}
