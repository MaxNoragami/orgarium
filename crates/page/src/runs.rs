//! Text runs, pills, and labels for what a block shows.
use crate::style::{self, BlockStyle};
use chrono::NaiveDate;
use gpui::{FontWeight, Hsla, Pixels, StrikethroughStyle, TextRun, UnderlineStyle, px};
use org_model::{AtomKind, MarkKind, PlanningKind, When};
use org_syntax::TodoKeywords;
use org_text::{Face, Piece, Shown, Widget};
use std::ops::Range;

/// Context needed to colour a block's widgets and pills.
#[derive(Clone, Copy)]
pub struct PillCtx<'a> {
    pub todo: &'a TodoKeywords,
    pub today: NaiveDate,
    /// Whether the heading owning this planning block is in a done state.
    pub done: bool,
    pub code_block: bool,
}

/// A pastel drawn behind a widget or a code block's language, with an optional inverted tail for two-part org-modern date pills.
#[derive(Clone, Debug)]
pub struct Pill {
    pub range: Range<usize>,
    pub bg: Hsla,
    pub tail: Option<(Range<usize>, Hsla)>,
    /// Extra horizontal padding around the text for unpadded labels such as a code block's language.
    pub pad: Pixels,
}

/// The head and optional inverted tail of a date or planning widget, each padded with a space on both sides.
pub fn date_parts(w: &Widget, today: NaiveDate) -> Option<(String, String)> {
    let (prefix, stamp) = match w {
        Widget::Date(t) => ("", t),
        Widget::Planning(kind, t) => {
            let name = match kind {
                PlanningKind::Scheduled => "Scheduled ",
                PlanningKind::Deadline => "Deadline ",
                PlanningKind::Closed => "Closed ",
            };
            (name, t)
        }
        _ => return None,
    };
    let (head, tail) = crate::dates::parts(stamp, today);
    let head = format!(" {prefix}{head} ");
    let tail = if tail.is_empty() {
        String::new()
    } else {
        format!(" {tail} ")
    };
    Some((head, tail))
}

/// Byte offset inside `shown` where a date pill's inverted tail begins, if it has one.
fn tail_split(w: &Widget, shown: &Range<usize>, today: NaiveDate) -> Option<usize> {
    let (head, tail) = date_parts(w, today)?;
    (!tail.is_empty()).then_some(shown.start + head.len())
}

/// What a widget says on the page. The chips of a heading or a setting (state, priority, tags) are drawn beside its text, so they say nothing in the text.
pub fn label(w: &Widget, beside: bool, today: NaiveDate) -> String {
    if let Some((head, tail)) = date_parts(w, today) {
        return format!("{head}{tail}");
    }
    match w {
        Widget::Todo(_) | Widget::Priority(_) | Widget::Tag(_) if beside => String::new(),
        Widget::Todo(k) => k.clone(),
        Widget::Priority(p) => p.to_string(),
        Widget::Tag(t) => t.clone(),
        Widget::Bullet(_) | Widget::Key(_) => String::new(),
        Widget::Properties(1) => " 1 property ".to_owned(),
        Widget::Properties(n) => format!(" {n} properties "),
        Widget::Object(kind) => object_label(kind, today),
        Widget::Space => " ".to_owned(),
        Widget::Date(_) | Widget::Planning(..) => unreachable!(),
    }
}

/// What an inline object drawn as one piece says: an entity's character, a link's target, math's TeX.
fn object_label(kind: &AtomKind, today: NaiveDate) -> String {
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
pub fn colors(w: &Widget, ctx: &PillCtx) -> (Hsla, Hsla) {
    match w {
        Widget::Planning(PlanningKind::Closed, _) => crate::chips::neutral(),
        Widget::Date(t) | Widget::Planning(_, t) if !t.active => crate::chips::neutral(),
        Widget::Planning(_, t) => {
            let date = match &t.when {
                When::At(m) | When::Range(m, _) => Some(m.date),
                When::Diary(_) => None,
            };
            match date {
                Some(d) if !ctx.done && d < ctx.today => crate::chips::overdue(),
                Some(d) if !ctx.done && d == ctx.today => crate::chips::due_today(),
                _ => crate::chips::date(),
            }
        }
        Widget::Date(_) | Widget::Object(AtomKind::Link(_)) => crate::chips::date(),
        Widget::Todo(k) => crate::chips::todo(k, ctx.todo.is_done(k)),
        Widget::Priority(p) => crate::chips::priority(*p),
        _ => crate::chips::neutral(),
    }
}

/// Runs over `shown.text` from the block's style, the faces over it, and its widgets, in one sweep.
pub fn runs(shown: &Shown, base: &BlockStyle, ctx: &PillCtx) -> Vec<TextRun> {
    let len = shown.text.len();
    let mut cuts = vec![0, len];
    for (r, _) in &shown.faces {
        cuts.extend([r.start, r.end]);
    }
    for p in &shown.pieces {
        let r = p.shown();
        cuts.extend([r.start, r.end]);
        if let Piece::Widget { widget, .. } = p
            && let Some(split) = tail_split(widget, &r, ctx.today)
        {
            cuts.push(split);
        }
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
        let tail = match over {
            Some(Piece::Widget { shown, widget, .. }) => {
                tail_split(widget, shown, ctx.today).is_some_and(|s| a >= s)
            }
            _ => false,
        };
        let here: Vec<&Face> = active.iter().map(|(_, f)| f).collect();
        out.push(run(base, b - a, &here, over, tail, ctx));
    }
    out
}

fn run(
    base: &BlockStyle,
    len: usize,
    faces: &[&Face],
    piece: Option<&Piece>,
    tail: bool,
    ctx: &PillCtx,
) -> TextRun {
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
    let lang = ctx.code_block && hidden_label;
    let is_date = matches!(widget, Some(Widget::Date(_) | Widget::Planning(..)));
    let chip = (style::chip_dates(base) && is_date) || lang;
    let weight = match (
        tail,
        chip || (is_date && base.family == style::SANS),
        has(&MarkKind::Bold),
    ) {
        (true, _, _) => FontWeight::SEMIBOLD,
        (false, true, _) => FontWeight::MEDIUM,
        (false, false, true) => FontWeight::BOLD,
        (false, false, false) => base.weight,
    };
    let family = match (chip, code && widget.is_none()) {
        (true, _) => style::SANS,
        (false, true) => style::MONO,
        (false, false) => base.family,
    };
    let muted = hidden_label || faces.iter().any(|f| **f == Face::Muted);
    let color = match (tail, widget, link, muted) {
        (true, _, _, _) => style::paper(),
        (false, Some(w), _, _) => colors(w, ctx).0,
        (false, _, true, _) => style::accent(),
        (false, _, _, true) => style::muted(),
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
    merged_faces(shown, |f| {
        matches!(
            f,
            Face::Code | Face::Mark(MarkKind::Code | MarkKind::Verbatim)
        )
    })
}

/// The shown ranges of inline `~code~` and `=verbatim=` marks, in order and merged.
pub fn inline_code_ranges(shown: &Shown) -> Vec<Range<usize>> {
    merged_faces(shown, |f| {
        matches!(f, Face::Mark(MarkKind::Code | MarkKind::Verbatim))
    })
}

fn merged_faces(shown: &Shown, pick: impl Fn(&Face) -> bool) -> Vec<Range<usize>> {
    let mut ranges: Vec<Range<usize>> = (shown.faces.iter())
        .filter(|(_, f)| pick(f))
        .map(|(r, _)| r.clone())
        .collect();
    ranges.sort_by_key(|r| r.start);
    let mut out: Vec<Range<usize>> = Vec::new();
    for r in ranges {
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

/// The shown ranges drawn on a pastel, with its color and optional inverted tail.
pub fn pills(shown: &Shown, ctx: &PillCtx) -> Vec<Pill> {
    shown
        .pieces
        .iter()
        .filter_map(|p| match p {
            Piece::Widget { shown, widget, .. }
                if !shown.is_empty() && *widget != Widget::Space =>
            {
                let (fg, bg) = colors(widget, ctx);
                let tail = tail_split(widget, shown, ctx.today).map(|s| (s..shown.end, fg));
                Some(Pill {
                    range: shown.clone(),
                    bg,
                    tail,
                    pad: px(0.),
                })
            }
            Piece::Hidden { shown, .. } if ctx.code_block && !shown.is_empty() => Some(Pill {
                range: shown.clone(),
                bg: style::chip(),
                tail: None,
                pad: px(6.),
            }),
            _ => None,
        })
        .collect()
}
