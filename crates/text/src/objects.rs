//! Decorations of inline objects: emphasis and links as styled text whose syntax hides away from the caret, and dates and other objects as widgets.
use crate::deco::{Deco, Face, Widget, conceal, revealed, style, widget};
use org_model::{AtomKind, MarkKind};
use org_syntax::spans::{Span, SpanKind};
use std::ops::Range;

/// An inline object: emphasis and links as styled text whose delimiters (or target) hide away from the caret; a date or a link without a label as a pill that opens as its text while the caret is in it; math and the like as widgets.
pub(crate) fn span(sp: Span, at: usize, text: &str, out: &mut Vec<Deco>) {
    let range = at + sp.range.start..at + sp.range.end;
    let path_end = match &sp.kind {
        SpanKind::Atom(AtomKind::Link(_)) => Some(sp.range.end - 2),
        SpanKind::Mark {
            kind: MarkKind::Link(_),
            inner,
            ..
        } => Some(inner.start - 2),
        _ => None,
    };
    if let Some(end) = path_end {
        path_breaks(text, sp.range.start + 2..end, at, out);
    }
    match sp.kind {
        SpanKind::Atom(AtomKind::Timestamp(t)) => {
            out.push(revealed(range.clone(), Widget::Date(t), range));
        }
        SpanKind::Atom(AtomKind::Link(target)) if range.len() >= 4 => {
            let inner = range.start + 2..range.end - 2;
            out.push(revealed(
                range.clone(),
                Widget::Object(AtomKind::Link(target.clone())),
                range.clone(),
            ));
            out.push(style(range.start..inner.start, Face::Muted));
            out.push(style(inner.clone(), Face::Mark(MarkKind::Link(target))));
            out.push(style(inner.end..range.end, Face::Muted));
        }
        SpanKind::Atom(kind) => out.push(widget(range, Widget::Object(kind))),
        SpanKind::Opaque(_) => {}
        SpanKind::Mark {
            kind: MarkKind::Footnote(_),
            children,
            ..
        } => {
            for c in children {
                span(c, at, text, out);
            }
        }
        SpanKind::Mark {
            kind,
            inner,
            children,
        } => {
            let inner = at + inner.start..at + inner.end;
            let link = matches!(kind, MarkKind::Link(_));
            out.push(conceal(range.start..inner.start, range.clone(), None));
            if link {
                out.push(style(range.start..inner.start, Face::Muted));
            }
            out.push(style(inner.clone(), Face::Mark(kind)));
            for c in children {
                span(c, at, text, out);
            }
            out.push(conceal(inner.end..range.end, range.clone(), None));
            if link {
                out.push(style(inner.end..range.end, Face::Muted));
            }
        }
    }
}

/// Each line break in a link's path at `path` of `text`, with the spaces and tabs around it, shown as the one space Org reads it as, whether the link is open or not, so opening a link adds no row.
fn path_breaks(text: &str, path: Range<usize>, at: usize, out: &mut Vec<Deco>) {
    let Some(p) = text.get(path.clone()).filter(|p| p.contains('\n')) else {
        return;
    };
    for (n, _) in p.match_indices('\n') {
        let from = p[..n].trim_end_matches([' ', '\t']).len();
        let to = n + 1 + (p[n + 1..].len() - p[n + 1..].trim_start_matches([' ', '\t']).len());
        let r = at + path.start + from..at + path.start + to;
        out.push(conceal(r, usize::MAX..usize::MAX, Some(" ".to_owned())));
    }
}
