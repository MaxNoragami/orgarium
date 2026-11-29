//! Text runs and labels for what a block shows.
use crate::style::{self, BlockStyle};
use gpui::{
    Font, FontStyle, FontWeight, Hsla, StrikethroughStyle, TextRun, UnderlineStyle, font, px,
};
use org_model::{AtomKind, MarkKind, PlanningKind};
use org_text::{Face, Piece, Shown, Widget};

/// What a widget says on the page. Heading chips (state, priority, tags)
/// are drawn beside the title, so they say nothing in the text.
pub fn label(w: &Widget, in_heading: bool, today: chrono::NaiveDate) -> String {
    match w {
        Widget::Todo(_) | Widget::Priority(_) | Widget::Tag(_) if in_heading => String::new(),
        Widget::Todo(k) => k.clone(),
        Widget::Priority(p) => p.to_string(),
        Widget::Tag(t) => t.clone(),
        Widget::Checkbox(_) => String::new(),
        Widget::Date(t) => format!(" {} ", crate::dates::label(t, today)),
        Widget::Planning(kind, t) => {
            let name = match kind {
                PlanningKind::Scheduled => "Scheduled",
                PlanningKind::Deadline => "Deadline",
                PlanningKind::Closed => "Closed",
            };
            format!(" {name} {} ", crate::dates::label(t, today))
        }
        Widget::Object(kind) => match kind {
            AtomKind::Timestamp(t) => crate::dates::label(t, today),
            other => crate::display::label(&org_model::Atom {
                kind: other.clone(),
                source: None,
            }),
        },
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

fn face(family: &'static str, weight: FontWeight, italic: bool) -> Font {
    Font {
        weight,
        style: if italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        },
        ..font(family)
    }
}

/// Runs over `shown.text` from the block's style, the faces over it, and
/// its widgets.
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
    cuts.windows(2)
        .filter(|w| w[0] < w[1])
        .map(|w| run(shown, base, w[0], w[1]))
        .collect()
}

fn run(shown: &Shown, base: &BlockStyle, a: usize, b: usize) -> TextRun {
    let faces: Vec<&Face> = shown
        .faces
        .iter()
        .filter(|(r, _)| r.start <= a && b <= r.end)
        .map(|(_, f)| f)
        .collect();
    let has = |k: &MarkKind| faces.iter().any(|f| matches!(f, Face::Mark(m) if m == k));
    let link = faces
        .iter()
        .any(|f| matches!(f, Face::Mark(MarkKind::Link(_) | MarkKind::Url)));
    let code =
        has(&MarkKind::Code) || has(&MarkKind::Verbatim) || faces.iter().any(|f| **f == Face::Code);
    let widget = shown.pieces.iter().find_map(|p| match p {
        Piece::Widget { shown, widget, .. } if shown.start <= a && b <= shown.end => Some(widget),
        _ => None,
    });
    let hidden_label = shown
        .pieces
        .iter()
        .any(|p| matches!(p, Piece::Hidden { shown, .. } if shown.start <= a && b <= shown.end));
    let weight = if has(&MarkKind::Bold) {
        FontWeight::BOLD
    } else {
        base.weight
    };
    let family = if code { style::MONO } else { base.family };
    let muted = hidden_label || faces.iter().any(|f| **f == Face::Muted);
    let color = match (widget, link, muted) {
        (Some(w), _, _) => colors(w).0,
        (_, true, _) => style::accent(),
        (_, _, true) => style::muted(),
        _ => base.color,
    };
    TextRun {
        len: b - a,
        font: face(family, weight, has(&MarkKind::Italic)),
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

/// Whether the character that ends at shown offset `d` is code.
pub fn code_at(shown: &Shown, d: usize) -> bool {
    shown.faces.iter().any(|(r, f)| {
        let code = matches!(
            f,
            Face::Code | Face::Mark(MarkKind::Code | MarkKind::Verbatim)
        );
        code && r.start < d && d <= r.end
    })
}

/// The shown ranges drawn on a pastel, with its color.
pub fn pills(shown: &Shown) -> Vec<(std::ops::Range<usize>, Hsla)> {
    shown
        .pieces
        .iter()
        .filter_map(|p| match p {
            Piece::Widget { shown, widget, .. } if !shown.is_empty() => {
                Some((shown.clone(), colors(widget).1))
            }
            _ => None,
        })
        .collect()
}
