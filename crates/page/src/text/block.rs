//! A block shaped from its shown text: lines wrapped to the column,
//! chips beside a heading, its gutter marker, and the caret's metrics.
use crate::chips::{self, Chip, ChipKind};
use crate::layout::{Gutter, Line, QUOTE_INDENT};
use crate::markers::Marker;
use crate::style::{self, BlockStyle};
use gpui::{Hsla, Pixels, SharedString, Window, point, px};
use org_model::BlockKind;
use org_text::{Note, Reveal, Shown, Widget};
use std::ops::Range;

pub struct Block {
    pub source: Range<usize>,
    pub top: Pixels,
    pub height: Pixels,
    /// Left of the text, in the column.
    pub left: Pixels,
    pub style: BlockStyle,
    pub shown: Shown,
    pub lines: Vec<Line>,
    pub pills: Vec<(Range<usize>, Hsla)>,
    pub chips: Vec<Chip>,
    pub gutter: Option<Gutter>,
    pub boxed: bool,
    pub depth: usize,
    /// The caret's offset from a row's top and its height: the font's
    /// ascent and descent, centred as the text is.
    pub glyph: (Pixels, Pixels),
}

fn planning_style() -> BlockStyle {
    BlockStyle {
        size: px(12.5),
        line_height: px(26.),
        family: style::SANS,
        color: style::muted(),
        ..style::block_style(&BlockKind::Paragraph(Default::default()))
    }
}

/// Where the caret stands in a row of `style` that is `line_height`
/// tall: its top offset and its height, from the font's metrics.
pub(super) fn glyph(style: &BlockStyle, line_height: Pixels, window: &Window) -> (Pixels, Pixels) {
    let font = gpui::Font {
        weight: style.weight,
        ..gpui::font(style.family)
    };
    let ts = window.text_system();
    let id = ts.resolve_font(&font);
    let h = ts.ascent(id, style.size) + ts.descent(id, style.size).abs();
    ((line_height - h) / 2., h)
}

fn block_style(kind: &BlockKind, depth: usize) -> BlockStyle {
    let mut s = match kind {
        BlockKind::Planning(_) => planning_style(),
        k => style::block_style(k),
    };
    s.indent += px(QUOTE_INDENT * depth as f32);
    s
}

/// Shape block `i` with the given source ranges revealed.
pub(super) fn shape(
    note: &Note,
    i: usize,
    reveal: &Reveal,
    depth: usize,
    width: Pixels,
    today: chrono::NaiveDate,
    window: &Window,
) -> Block {
    let (block, source) = note.block(i).expect("block to shape");
    let heading = matches!(block.kind, BlockKind::Heading(_));
    let shown = note.shown(i, reveal, &|w| super::runs::label(w, heading, today));
    let mut style = block_style(&block.kind, depth);
    let middle = crate::shape::optical_middle(window, &style, if heading { 0.34 } else { 0.21 });
    let (chips, left_chips_end) = side_chips(&shown, heading, &style, middle, window);
    let left = left_chips_end.unwrap_or(style.indent);
    let runs = super::runs::runs(&shown, &style);
    let wrap = (width - left - px(8.)).max(px(40.));
    let (mut lines, mut top) = shape_lines(&shown, &runs, &style, wrap, window);
    let key = key_width(&block.kind, &source, &shown, &lines, &style);
    if key > px(0.)
        && lines
            .iter()
            .any(|l| !l.wrapped.wrap_boundaries().is_empty())
    {
        (lines, top) = shape_lines(&shown, &runs, &style, wrap + key, window);
    }
    let left = left - key;
    let mut chips = chips;
    place_tags(&mut chips, &lines, left, width, &style);
    if let BlockKind::Keyword(k) = &block.kind
        && !shown.text.starts_with("#+")
    {
        let y = middle - px(chips::HEIGHT) / 2.;
        let key = Chip::new(
            window,
            k.key.to_lowercase(),
            ChipKind::Label,
            chips::setting(),
        );
        chips.push(key.at(px(-chips::text_pad()), y));
    }
    let fence = matches!(block.kind, BlockKind::Begin(_) | BlockKind::End(_));
    let height = if lines.is_empty() && !fence {
        style.line_height
    } else {
        top
    };
    if height == px(0.) {
        style.above = px(0.);
    }
    // A heading whose prefix shows as text has no bullet beside it.
    let gutter = gutter(&block.kind, &style, middle).filter(|_| !shown.text.starts_with('*'));
    let glyph = glyph(&style, style.line_height, window);
    let pills = if heading {
        Vec::new()
    } else {
        super::runs::pills(&shown)
    };
    Block {
        source,
        top: px(0.),
        height,
        left,
        boxed: matches!(block.kind, BlockKind::Verbatim(_)),
        depth,
        glyph,
        style,
        shown,
        lines,
        pills,
        chips,
        gutter,
    }
}

/// How far a setting's or title's revealed `#+key:` reaches before its
/// value: drawn left of it, the value stays where it is without the key.
fn key_width(
    kind: &BlockKind,
    source: &Range<usize>,
    shown: &Shown,
    lines: &[Line],
    style: &BlockStyle,
) -> Pixels {
    let key = match kind {
        BlockKind::Keyword(k) => k.indent.len() + 2 + k.key.len() + 1 + k.gap.len(),
        BlockKind::Title(t) => t.indent.len() + 2 + t.key.len() + 1 + t.gap.len(),
        _ => return px(0.),
    };
    let d = shown.to_shown(source.start + key);
    lines
        .first()
        .filter(|l| d > 0 && d <= l.wrapped.len())
        .and_then(|l| l.wrapped.position_for_index(d, style.line_height))
        .map_or(px(0.), |p| p.x)
}

/// The shown text shaped into lines wrapped at `wrap`; their total height.
fn shape_lines(
    shown: &Shown,
    runs: &[gpui::TextRun],
    style: &BlockStyle,
    wrap: Pixels,
    window: &Window,
) -> (Vec<Line>, Pixels) {
    let mut lines = Vec::new();
    let mut top = px(0.);
    if !shown.text.is_empty() {
        let shaped = window
            .text_system()
            .shape_text(
                SharedString::from(shown.text.clone()),
                style.size,
                runs,
                Some(wrap),
                None,
            )
            .unwrap_or_default();
        let mut start = 0;
        for wrapped in shaped {
            let h = wrapped
                .size(style.line_height)
                .height
                .max(style.line_height);
            let len = wrapped.len();
            lines.push(Line {
                wrapped,
                start,
                top,
            });
            start += len + 1;
            top += h;
        }
    }
    (lines, top)
}

/// A heading's state and priority before its title, its tags after it.
fn side_chips(
    shown: &Shown,
    heading: bool,
    style: &BlockStyle,
    middle: Pixels,
    window: &Window,
) -> (Vec<Chip>, Option<Pixels>) {
    if !heading {
        return (Vec::new(), None);
    }
    let y = middle - px(chips::HEIGHT) / 2.;
    let mut x = style.indent;
    let mut out = Vec::new();
    let mut tags = Vec::new();
    for p in &shown.pieces {
        let org_text::Piece::Widget { widget, .. } = p else {
            continue;
        };
        let (text, kind) = match widget {
            Widget::Todo(k) => (k.clone(), ChipKind::Todo),
            Widget::Priority(c) => (c.to_string(), ChipKind::Priority),
            Widget::Tag(t) => {
                tags.push(t.clone());
                continue;
            }
            _ => continue,
        };
        let chip = Chip::new(window, text, kind, super::runs::colors(widget)).at(x, y);
        x += chip.width() + px(chips::GAP);
        out.push(chip);
    }
    let end = (!out.is_empty()).then_some(x + px(2.));
    for (n, t) in tags.into_iter().enumerate() {
        out.push(Chip::new(window, t, ChipKind::Tags(n), chips::neutral()).at(px(0.), y));
    }
    (out, end)
}

/// Tags follow the title's last row, wrapping to a new row if needed.
fn place_tags(chips: &mut [Chip], lines: &[Line], left: Pixels, width: Pixels, style: &BlockStyle) {
    let (mut x, mut y) = match lines.last() {
        Some(l) => {
            let end = l
                .wrapped
                .position_for_index(l.wrapped.len(), style.line_height)
                .unwrap_or_default();
            (left + end.x + px(10.), l.top + end.y)
        }
        None => (left, px(0.)),
    };
    for c in chips
        .iter_mut()
        .filter(|c| matches!(c.kind, ChipKind::Tags(_)))
    {
        if x + c.width() > width {
            x = left;
            y += style.line_height;
        }
        let top = c.bounds.origin.y + y;
        c.bounds.origin = point(x, top);
        x += c.width() + px(chips::GAP);
    }
}

fn gutter(kind: &BlockKind, style: &BlockStyle, middle: Pixels) -> Option<Gutter> {
    let (marker, size, checkbox) = match kind {
        BlockKind::Heading(h) => (
            Marker::Heading(h.level),
            px(14. - (h.level.min(4) as f32 - 1.)),
            false,
        ),
        BlockKind::ListItem(item) => match item.checkbox() {
            Some(c) => (Marker::Check(c), px(13.), true),
            None => (Marker::Bullet(item.indent.len() / 2), px(11.), false),
        },
        _ => return None,
    };
    let x = if matches!(kind, BlockKind::Heading(_)) {
        style.indent - px(crate::shape::BULLET_COLUMN)
    } else {
        style.indent - px(14.)
    };
    Some(Gutter {
        marker,
        center: point(x, middle),
        size,
        checkbox,
    })
}
