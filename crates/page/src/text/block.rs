//! A block shaped from its shown text: lines wrapped to the column,
//! chips beside a heading, its gutter marker, and the caret's metrics.
use super::breaker::{self, Widths, Wrap};
use super::line::Line;
use crate::chips::{self, Chip, ChipKind};
use crate::layout::{Gutter, QUOTE_INDENT};
use crate::style::{self, BlockStyle};
use gpui::{Hsla, Pixels, SharedString, Window, point, px};
use org_model::BlockKind;
use org_text::{Note, Piece, Reveal, Shown, Widget};
use std::ops::Range;

/// What every block of one layout is shaped with: the column's width, today, and the glyphs measured before.
pub struct Pass<'a> {
    pub width: Pixels,
    pub today: chrono::NaiveDate,
    pub widths: &'a Widths,
}

/// Where a block sits: inside how many quotes, and, under a list item,
/// the x its text starts at.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub depth: usize,
    pub indent: Option<Pixels>,
}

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
    pub place: Place,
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

fn block_style(kind: &BlockKind, place: Place) -> BlockStyle {
    let mut s = match kind {
        BlockKind::Planning(_) => planning_style(),
        k => style::block_style(k),
    };
    if let Some(x) = place.indent {
        let pad = if matches!(kind, BlockKind::Verbatim(_)) {
            px(12.)
        } else {
            px(0.)
        };
        s.indent = x + pad;
    }
    s.indent += px(QUOTE_INDENT * place.depth as f32);
    s
}

/// Shape block `i` with the given source ranges revealed.
pub(super) fn shape(
    note: &Note,
    i: usize,
    reveal: &Reveal,
    place: Place,
    pass: &Pass,
    window: &Window,
) -> Block {
    let (width, today) = (pass.width, pass.today);
    let (block, source) = note.block(i).expect("block to shape");
    let heading = matches!(block.kind, BlockKind::Heading(_));
    let shown = note.shown(i, reveal, &|w| super::runs::label(w, heading, today));
    let style = block_style(&block.kind, place);
    let middle = crate::shape::optical_middle(window, &style, if heading { 0.34 } else { 0.21 });
    let (mut chips, left_chips_end) = side_chips(&shown, heading, &style, middle, window);
    let left = left_chips_end.unwrap_or(style.indent);
    let runs = super::runs::runs(&shown, &style);
    let wrap = (width - left - px(8.)).max(px(40.));
    let (lines, top) = shape_lines(
        note.text(),
        &shown,
        &runs,
        &style,
        (wrap, pass.widths),
        window,
    );
    place_tags(&mut chips, &lines, left, width, &style);
    if let BlockKind::Keyword(k) = &block.kind
        && matches!(shown.pieces.first(), Some(Piece::Hidden { .. }))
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
    let height = if lines.is_empty() {
        style.line_height
    } else {
        top
    };
    let gutter = super::gutter::gutter(&shown, &style, middle, window);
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
        place,
        glyph,
        style,
        shown,
        lines,
        pills,
        chips,
        gutter,
    }
}

/// The shown text shaped into rows `wrap` wide; `text` is the note's.
fn shape_lines(
    text: &str,
    shown: &Shown,
    runs: &[gpui::TextRun],
    style: &BlockStyle,
    (wrap, widths): (Pixels, &Widths),
    window: &Window,
) -> (Vec<Line>, Pixels) {
    if shown.text.is_empty() {
        return (Vec::new(), px(0.));
    }
    let space = space_width(style, window);
    let code_ranges = super::runs::code_ranges(shown);
    let code = |d: usize| super::runs::code_at(&code_ranges, d);
    let hang = |d: usize| hang_end(shown, d) - d;
    let hidden = |d: usize| space * hidden_columns(text, shown, d) as f32;
    let atoms: Vec<std::ops::Range<usize>> = (shown.pieces.iter())
        .filter_map(|p| match p {
            Piece::Widget { shown, .. } if !shown.is_empty() => Some(shown.clone()),
            _ => None,
        })
        .collect();
    let wrap = Wrap {
        width: wrap,
        size: style.size,
        line_height: style.line_height,
        code: &code,
        hang: &hang,
        hidden: &hidden,
        tab: space * 8.,
        atoms: &atoms,
        widths,
    };
    breaker::shape(&shown.text, runs, &wrap, window)
}

/// How wide a space is in the block's face: a tab stop is eight.
fn space_width(style: &BlockStyle, window: &Window) -> Pixels {
    let run = gpui::TextRun {
        len: 1,
        font: gpui::Font {
            weight: style.weight,
            ..gpui::font(style.family)
        },
        color: style.color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let space = SharedString::new_static(" ");
    window
        .text_system()
        .shape_line(space, style.size, &[run], None)
        .width()
}

/// Where the ranges that hang from shown offset `d` end.
fn hang_end(shown: &Shown, d: usize) -> usize {
    let mut end = d;
    while let Some(r) = shown.hangs.iter().find(|r| r.start == end) {
        end = r.end;
    }
    end
}

/// The columns of indentation hidden where the line at `d` starts.
fn hidden_columns(text: &str, shown: &Shown, d: usize) -> usize {
    shown
        .pieces
        .iter()
        .filter_map(|p| match p {
            Piece::Hidden { source, shown } if shown.start == d && shown.is_empty() => {
                Some(&text[source.clone()])
            }
            _ => None,
        })
        .filter(|s| s.chars().all(|c| c == ' ' || c == '\t'))
        .map(style::columns)
        .sum()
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
        let org_text::Piece::Widget { widget, source, .. } = p else {
            continue;
        };
        let (text, kind) = match widget {
            Widget::Todo(k) => (k.clone(), ChipKind::Todo),
            Widget::Priority(c) => (c.to_string(), ChipKind::Priority),
            Widget::Tag(t) => {
                tags.push((t.clone(), source.clone()));
                continue;
            }
            _ => continue,
        };
        let colors = super::runs::colors(widget);
        let chip = Chip::new(window, text, kind, colors)
            .at(x, y)
            .of(source.clone());
        x += chip.width() + px(chips::GAP);
        out.push(chip);
    }
    let end = (!out.is_empty()).then_some(x + px(2.));
    for (n, (t, source)) in tags.into_iter().enumerate() {
        let chip = Chip::new(window, t, ChipKind::Tags(n), chips::neutral());
        out.push(chip.at(px(0.), y).of(source));
    }
    (out, end)
}

/// Tags follow the title's last row, wrapping to a new row if needed.
fn place_tags(chips: &mut [Chip], lines: &[Line], left: Pixels, width: Pixels, style: &BlockStyle) {
    let (mut x, mut y) = match lines.last() {
        Some(l) => {
            let r = l.rows.len() - 1;
            let row_top = l.top + style.line_height * r as f32;
            (left + l.x(r, l.len) + px(10.), row_top)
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
