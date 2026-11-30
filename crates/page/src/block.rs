//! A block shaped from its shown text: lines wrapped to the column, chips beside a heading, its gutter marker, and the caret's metrics.
use super::breaker::{self, Caches, Wrap};
use super::gutter::{Gutter, optical_middle};
use super::layout::QUOTE_INDENT;
use super::line::Line;
use crate::chips::{self, Chip, ChipKind};
use crate::style::{self, BlockStyle};
use gpui::{Hsla, Pixels, SharedString, Window, point, px};
use org_model::BlockKind;
use org_text::{Note, Piece, Reveal, Shown, Widget};
use std::ops::Range;

/// What every block of one layout is shaped with: the column's width, today, and what earlier layouts measured and shaped.
pub struct Pass<'a> {
    pub width: Pixels,
    pub today: chrono::NaiveDate,
    pub caches: &'a Caches,
}

/// Where a block sits: inside how many quotes, and, under a list item, the x its text starts at.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub depth: usize,
    pub indent: Option<Pixels>,
}

pub struct Block {
    pub source: Range<usize>,
    /// Where the block starts down the page, as drawn: always `down` in pixels.
    pub top: Pixels,
    pub(crate) down: super::down::Down,
    pub height: Pixels,
    /// Left of the text, in the column.
    pub left: Pixels,
    pub style: BlockStyle,
    /// What the block shows, its text offsets counted from the block's start.
    pub shown: Shown,
    pub lines: Vec<Line>,
    pub pills: Vec<(Range<usize>, Hsla)>,
    /// The chips, each standing for text counted from the block's start.
    pub chips: Vec<Chip>,
    pub gutter: Option<Gutter>,
    pub boxed: bool,
    pub place: Place,
    /// The caret's offset from a row's top and its height: the font's ascent and descent, centred as the text is.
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

/// Where the caret stands in a row of `style` that is `line_height` tall: its top offset and its height, from the font's metrics.
pub(super) fn glyph(style: &BlockStyle, line_height: Pixels, window: &Window) -> (Pixels, Pixels) {
    let font = style::face(style.family, style.weight, false);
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
    let middle = optical_middle(window, &style, if heading { 0.34 } else { 0.21 });
    let (mut chips, left_chips_end) = side_chips(&shown, &style, middle, window);
    let left = left_chips_end.unwrap_or(style.indent);
    let runs = super::runs::runs(&shown, &style);
    let wrap = (width - left - px(8.)).max(px(40.));
    let (lines, top) = shape_lines(
        note.text(),
        &shown,
        &runs,
        &style,
        (wrap, pass.caches),
        window,
    );
    place_tags(&mut chips, &lines, left, width, &style);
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
    let (shown, chips) = from_start(shown, chips, source.start);
    Block {
        source,
        top: px(0.),
        down: Default::default(),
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

/// What `shown` and `chips` stand for, as offsets from `start`, so a block that moves keeps them.
fn from_start(mut shown: Shown, mut chips: Vec<Chip>, start: usize) -> (Shown, Vec<Chip>) {
    let local = |r: &mut Range<usize>| *r = r.start - start..r.end - start;
    for piece in &mut shown.pieces {
        match piece {
            Piece::Text { source, .. }
            | Piece::Hidden { source, .. }
            | Piece::Widget { source, .. } => local(source),
        }
    }
    chips
        .iter_mut()
        .filter_map(|c| c.source.as_mut())
        .for_each(local);
    (shown, chips)
}

impl Block {
    /// Put the block at `down` on the page.
    pub(crate) fn set_down(&mut self, down: super::down::Down) {
        self.down = down;
        self.top = down.px();
    }

    /// Where text offset `at` shows in the block.
    pub fn to_shown(&self, at: usize) -> usize {
        self.shown.to_shown(at.saturating_sub(self.source.start))
    }

    /// The text offset at shown offset `at`.
    pub fn to_source(&self, at: usize) -> usize {
        self.source.start + self.shown.to_source(at)
    }

    /// The text `piece` of the block stands for.
    pub fn source_of(&self, piece: &Piece) -> Range<usize> {
        let r = piece.source();
        self.source.start + r.start..self.source.start + r.end
    }
}

/// The shown text shaped into rows `wrap` wide; `text` is the note's.
fn shape_lines(
    text: &str,
    shown: &Shown,
    runs: &[gpui::TextRun],
    style: &BlockStyle,
    (wrap, caches): (Pixels, &Caches),
    window: &Window,
) -> (Vec<Line>, Pixels) {
    if shown.text.is_empty() {
        return (Vec::new(), px(0.));
    }
    let space = space_width(style, window);
    let code = super::runs::code_ranges(shown);
    let mut hangs = shown.hangs.clone();
    hangs.sort_by_key(|r| r.start);
    let hidden = hidden_indents(text, shown, space);
    let atoms: Vec<Range<usize>> = (shown.pieces.iter())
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
        hangs: &hangs,
        hidden: &hidden,
        tab: space * 8.,
        atoms: &atoms,
        caches,
    };
    breaker::shape(&shown.text, runs, &wrap, window)
}

/// How wide a space is in the block's face: a tab stop is eight.
fn space_width(style: &BlockStyle, window: &Window) -> Pixels {
    let run = gpui::TextRun {
        len: 1,
        font: style::face(style.family, style.weight, false),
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

/// Each shown offset where hidden indentation was cut, and how wide that indentation is, in order.
fn hidden_indents(text: &str, shown: &Shown, space: Pixels) -> Vec<(usize, Pixels)> {
    let mut out: Vec<(usize, Pixels)> = Vec::new();
    for p in &shown.pieces {
        let Piece::Hidden { source, shown } = p else {
            continue;
        };
        let cut = &text[source.clone()];
        if !shown.is_empty() || !cut.chars().all(|c| c == ' ' || c == '\t') {
            continue;
        }
        let w = space * org_syntax::columns(cut) as f32;
        match out.last_mut() {
            Some(last) if last.0 == shown.start => last.1 += w,
            _ => out.push((shown.start, w)),
        }
    }
    out
}

/// A heading's state and priority before its title and its tags after it; a setting's key in the key column.
fn side_chips(
    shown: &Shown,
    style: &BlockStyle,
    middle: Pixels,
    window: &Window,
) -> (Vec<Chip>, Option<Pixels>) {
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
            Widget::Key(k) => {
                let key = Chip::new(window, k.clone(), ChipKind::Label, chips::setting());
                out.push(key.at(px(-chips::text_pad()), y).of(source.clone()));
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
    let end = (x > style.indent).then_some(x + px(2.));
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
