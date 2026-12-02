//! Text runs and labels for what a block shows.
use crate::style::{self, BlockStyle};
use gpui::{FontWeight, Hsla, StrikethroughStyle, TextRun, UnderlineStyle, px};
use org_model::{AtomKind, MarkKind, PlanningKind};
use org_text::{Face, Piece, Shown, Widget};
use std::ops::Range;

/// What a widget says on the page. The chips of a heading or a setting (state, priority, tags) are drawn beside its text, so they say nothing in the text.
pub fn label(w: &Widget, beside: bool, today: chrono::NaiveDate) -> String {
    match w {
        Widget::Todo(_) | Widget::Priority(_) | Widget::Tag(_) if beside => String::new(),
        Widget::Todo(k) => k.clone(),
        Widget::Priority(p) => p.to_string(),
        Widget::Tag(t) => t.clone(),
        Widget::Bullet(_) | Widget::Key(_) => String::new(),
        Widget::Properties(1) => " 1 property ".to_owned(),
        Widget::Properties(n) => format!(" {n} properties "),
        Widget::Date(t) => format!(" {} ", crate::dates::label(t, today)),
        Widget::Planning(kind, t) => {
            let name = match kind {
                PlanningKind::Scheduled => "Scheduled",
                PlanningKind::Deadline => "Deadline",
                PlanningKind::Closed => "Closed",
            };
            format!(" {name} {} ", crate::dates::label(t, today))
        }
        Widget::Object(kind) => object_label(kind, today),
        Widget::Space => " ".to_owned(),
    }
}

/// What an inline object drawn as one piece says: an entity's character, a link's target, math's TeX.
fn object_label(kind: &AtomKind, today: chrono::NaiveDate) -> String {
    match kind {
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
        AtomKind::Timestamp(t) => crate::dates::label(t, today),
    }
}

/// The pastel behind a widget and its text color.
pub fn colors(w: &Widget) -> (Hsla, Hsla) {
    match w {
        Widget::Date(t) | Widget::Planning(_, t) if !t.active => crate::chips::neutral(),
        Widget::Date(_) | Widget::Planning(..) => crate::chips::date(),
        Widget::Todo(k) => crate::chips::todo(k, k == "DONE"),
        Widget::Priority(p) => crate::chips::priority(*p),
        _ => crate::chips::neutral(),
    }
}

/// Runs over `shown.text` from the block's style, the faces over it, and its widgets, in one sweep.
pub fn runs(shown: &Shown, base: &BlockStyle) -> Vec<TextRun> {
    let len = shown.text.len();
    let mut cuts = vec![0, len];
    for (r, _) in &shown.faces {
        cuts.extend([r.start, r.end]);
    }
    for p in &shown.pieces {
        cuts.extend([p.shown().start, p.shown().end]);
    }
    cuts.retain(|c| *c <= len);
    cuts.sort_unstable();
    cuts.dedup();
    let mut faces: Vec<&(Range<usize>, Face)> = shown.faces.iter().collect();
    faces.sort_by_key(|(r, _)| r.start);
    let (mut next, mut piece) = (0, 0);
    let mut active: Vec<&(Range<usize>, Face)> = Vec::new();
    let mut out = Vec::new();
    for w in cuts.windows(2).filter(|w| w[0] < w[1]) {
        let (a, b) = (w[0], w[1]);
        while let Some(f) = faces.get(next).filter(|(r, _)| r.start <= a) {
            active.push(f);
            next += 1;
        }
        active.retain(|(r, _)| b <= r.end);
        while shown.pieces.get(piece).is_some_and(|p| p.shown().end <= a) {
            piece += 1;
        }
        let over = shown.pieces.get(piece).filter(|p| p.shown().start <= a);
        let here: Vec<&Face> = active.iter().map(|(_, f)| f).collect();
        out.push(run(base, b - a, &here, over));
    }
    out
}

fn run(base: &BlockStyle, len: usize, faces: &[&Face], piece: Option<&Piece>) -> TextRun {
    let has = |k: &MarkKind| faces.iter().any(|f| matches!(f, Face::Mark(m) if m == k));
    let widget = match piece {
        Some(Piece::Widget { widget, .. }) if *widget != Widget::Space => Some(widget),
        _ => None,
    };
    let link = widget.is_none()
        && faces
            .iter()
            .any(|f| matches!(f, Face::Mark(MarkKind::Link(_) | MarkKind::Url)));
    let code =
        has(&MarkKind::Code) || has(&MarkKind::Verbatim) || faces.iter().any(|f| **f == Face::Code);
    let hidden_label = matches!(piece, Some(Piece::Hidden { .. }));
    let chip =
        style::chip_dates(base) && matches!(widget, Some(Widget::Date(_) | Widget::Planning(..)));
    let weight = match (chip, has(&MarkKind::Bold)) {
        (true, _) => FontWeight::MEDIUM,
        (false, true) => FontWeight::BOLD,
        (false, false) => base.weight,
    };
    let family = match (chip, code && widget.is_none()) {
        (true, _) => style::SANS,
        (false, true) => style::MONO,
        (false, false) => base.family,
    };
    let muted = hidden_label || faces.iter().any(|f| **f == Face::Muted);
    let color = match (widget, link, muted) {
        (Some(w), _, _) => colors(w).0,
        (_, true, _) => style::accent(),
        (_, _, true) => style::muted(),
        _ => base.color,
    };
    TextRun {
        len,
        font: style::face(family, weight, has(&MarkKind::Italic)),
        color,
        background_color: None,
        underline: (has(&MarkKind::Underline) || link).then(|| UnderlineStyle {
            thickness: px(1.),
            color: Some(if link { style::faint() } else { color }),
            wavy: false,
        }),
        strikethrough: has(&MarkKind::Strike).then(|| StrikethroughStyle {
            thickness: px(1.),
            color: Some(color),
        }),
    }
}

/// The shown ranges set in code, in order and merged.
pub fn code_ranges(shown: &Shown) -> Vec<Range<usize>> {
    let mut code: Vec<Range<usize>> = (shown.faces.iter())
        .filter(|(_, f)| {
            matches!(
                f,
                Face::Code | Face::Mark(MarkKind::Code | MarkKind::Verbatim)
            )
        })
        .map(|(r, _)| r.clone())
        .collect();
    code.sort_by_key(|r| r.start);
    let mut out: Vec<Range<usize>> = Vec::new();
    for r in code {
        match out.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => out.push(r),
        }
    }
    out
}

/// Whether the character that ends at shown offset `d` is in `code`, from [`code_ranges`].
pub fn code_at(code: &[Range<usize>], d: usize) -> bool {
    let k = code.partition_point(|r| r.end < d);
    code.get(k).is_some_and(|r| r.start < d && d <= r.end)
}

/// The shown ranges drawn on a pastel, with its color.
pub fn pills(shown: &Shown) -> Vec<(std::ops::Range<usize>, Hsla)> {
    shown
        .pieces
        .iter()
        .filter_map(|p| match p {
            Piece::Widget { shown, widget, .. }
                if !shown.is_empty() && *widget != Widget::Space =>
            {
                Some((shown.clone(), colors(widget).1))
            }
            _ => None,
        })
        .collect()
}
