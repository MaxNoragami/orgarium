//! A block shaped from its shown text: lines wrapped to the column, chips beside a heading, its gutter marker, and the caret's metrics.
use super::breaker::{self, Caches, ChipFace, Wrap};
use super::gutter::{Gutter, optical_middle};
use super::layout::QUOTE_INDENT;
use super::line::Line;
use super::runs::{Pill, PillCtx};
use crate::chips::{self, Chip, ChipKind};
use crate::style::{self, BlockStyle};
use gpui::{Pixels, SharedString, Window, point, px};
use org_syntax::TodoKeywords;
use org_text::{Look, Note, Piece, Reveal, Shown, Widget};
use std::ops::Range;

/// Revealed ranges, each a start and an end.
pub type Wide = Vec<(usize, usize)>;

impl Place {
    /// How many quote cards a block's text sits inside: those around it, and a fence's own.
    pub fn cards(&self) -> usize {
        let fence = matches!(self.look, Look::QuoteOpen | Look::QuoteClose);
        self.depth + usize::from(fence)
    }
}

/// What every block of one layout is shaped with: the column's width, today, the note's TODO states, and what earlier layouts measured and shaped.
pub struct Pass<'a> {
    pub width: Pixels,
    pub today: chrono::NaiveDate,
    pub todo: &'a TodoKeywords,
    pub caches: &'a Caches,
    /// The revealed ranges, as last laid out and now, that reach past the block they start in.
    pub wide: (Wide, Wide),
}

/// Where a block sits and how it is set, from its block decorations: inside how many quotes, under a list item the x its text starts at, its look, and whether a planning block's heading is done. A setting or the title takes its column from its look alone, not from its indentation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub depth: usize,
    pub indent: Option<Pixels>,
    pub look: Look,
    pub done: bool,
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
    pub pills: Vec<Pill>,
    /// Shown ranges of inline `~code~` and `=verbatim=` drawn on a subtle chip fill behind the text.
    pub code_bg: Vec<Range<usize>>,
    /// Where a pill set as a chip starts below its row's top, as the chips beside the text do.
    pub chip_top: Option<Pixels>,
    /// The chips, each standing for text counted from the block's start.
    pub chips: Vec<Chip>,
    pub gutter: Option<Gutter>,
    pub place: Place,
    /// The caret's offset from a row's top and its height: the font's ascent and descent, centred as the text is.
    pub glyph: (Pixels, Pixels),
}

/// Where the caret stands in a row of `style` that is `line_height` tall: its top offset and its height, from the font's metrics.
pub(super) fn glyph(style: &BlockStyle, line_height: Pixels, window: &Window) -> (Pixels, Pixels) {
    let font = style::face(style.family, style.weight, false);
    let ts = window.text_system();
    let id = ts.resolve_font(&font);
    let h = ts.ascent(id, style.size) + ts.descent(id, style.size).abs();
    ((line_height - h) / 2., h)
}

/// How block of `place` is set in a column `width` wide, and how far in from the column's edge its text ends: inside the quote cards around it, under the list item that holds it.
fn block_style(place: Place, width: Pixels) -> (BlockStyle, Pixels) {
    let mut s = style::block_style(place.look);
    let x = place.indent.filter(|_| !in_settings(place.look));
    if let Some(x) = x {
        let pad = if place.look == Look::Code {
            px(12.)
        } else {
            px(0.)
        };
        s.indent = x + pad;
    }
    let depth = place.cards();
    let drawn = super::quotes::drawn_depth(depth, x.unwrap_or_default(), width);
    s.indent += px(QUOTE_INDENT * drawn as f32);
    (s, super::quotes::right_inset(drawn))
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
    let (_, source) = note.block(i).expect("block to shape");
    let heading = matches!(place.look, Look::Heading(_));
    let beside = heading || place.look == Look::Setting;
    let ctx = PillCtx {
        todo: pass.todo,
        today,
        done: place.done,
        code_block: place.look == Look::Code,
    };
    let shown = note.shown(i, reveal, &|w| super::runs::label(w, beside, today));
    let (style, inset) = block_style(place, width);
    let middle = optical_middle(window, &style, if heading { 0.34 } else { 0.21 });
    let (mut chips, left_chips_end) = side_chips(&shown, &style, middle, &ctx, window);
    let left = style.indent;
    let first_indent = left_chips_end.map_or(px(0.), |end| (end - style.indent).max(px(0.)));
    let runs = super::runs::runs(&shown, &style, &ctx);
    let wrap = (width - inset - left - px(8.)).max(px(40.));
    let (chip, chip_top) = match place.look {
        Look::Planning | Look::Properties => {
            (None, Some((style.line_height - px(chips::HEIGHT)) / 2.))
        }
        Look::Code => (
            Some((px(chips::LABEL), px(0.), false)),
            Some((style.line_height - px(chips::HEIGHT)) / 2.),
        ),
        Look::Setting => (
            Some((px(chips::LABEL), middle - style.line_height / 2., true)),
            Some(middle - px(chips::HEIGHT) / 2.),
        ),
        _ => (
            Some((px(chips::LABEL), middle - style.line_height / 2., false)),
            Some(middle - px(chips::HEIGHT) / 2.),
        ),
    };
    let (lines, top) = shape_lines(
        note.text(),
        &shown,
        &runs,
        &style,
        (wrap, first_indent, pass.caches, place.look, chip),
        window,
    );
    let tag_rows = place_tags(
        &mut chips,
        &lines,
        (left, first_indent, width, heading),
        &style,
    );
    let text = if lines.is_empty() {
        style.line_height
    } else {
        top
    };
    let height = text + style.line_height * tag_rows as f32;
    let gutter = super::gutter::gutter(&shown, &style, middle, window);
    let glyph = glyph(&style, style.line_height, window);
    let pills = super::runs::pills(&shown, &ctx);
    let code_bg = super::runs::inline_code_ranges(&shown);
    let (shown, chips) = from_start(shown, chips, source.start);
    Block {
        source,
        top: px(0.),
        down: Default::default(),
        height,
        left,
        place,
        glyph,
        style,
        shown,
        lines,
        pills,
        code_bg,
        chip_top,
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
    /// A block that holds nothing, left in a laid-out block's place while it is laid out again, so the blocks after it stay where they are in the list.
    pub(crate) fn hole() -> Self {
        Block {
            source: 0..0,
            top: px(0.),
            down: Default::default(),
            height: px(0.),
            left: px(0.),
            style: style::block_style(Look::Paragraph),
            shown: Shown::default(),
            lines: Vec::new(),
            pills: Vec::new(),
            code_bg: Vec::new(),
            chip_top: None,
            chips: Vec::new(),
            gutter: None,
            place: Place {
                depth: 0,
                indent: None,
                look: Look::Paragraph,
                done: false,
            },
            glyph: (px(0.), px(0.)),
        }
    }

    /// Put the block at `down` on the page.
    pub(crate) fn set_down(&mut self, down: super::down::Down) {
        self.down = down;
        self.top = down.px();
    }

    /// How many quote cards its text sits inside: those around it, and a fence's own.
    pub fn cards(&self) -> usize {
        self.place.cards()
    }

    /// Whether the block sits on a card, as code does.
    pub fn boxed(&self) -> bool {
        self.place.look == Look::Code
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

/// Whether a block of `look` keeps a row with nothing to show, where the arrow keys stop and a click lands: a setting or the title, whose key and value can all be hidden, and a quote's fence, its card's padding.
fn keeps_row(look: Look) -> bool {
    in_settings(look) || matches!(look, Look::QuoteOpen | Look::QuoteClose)
}

/// Whether a block of `look` is in the settings block: a setting or the title.
fn in_settings(look: Look) -> bool {
    matches!(look, Look::Setting | Look::Title)
}

/// The shown text shaped into rows `wrap` wide; `text` is the note's.
fn shape_lines(
    text: &str,
    shown: &Shown,
    runs: &[gpui::TextRun],
    style: &BlockStyle,
    (wrap, first_indent, caches, look, chip): (Pixels, Pixels, &Caches, Look, Option<ChipFace>),
    window: &Window,
) -> (Vec<Line>, Pixels) {
    if shown.text.is_empty() && !keeps_row(look) {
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
        first_indent,
        size: style.size,
        line_height: style.line_height,
        code: &code,
        hangs: &hangs,
        hidden: &hidden,
        tab: space * 8.,
        reach: if in_settings(look) {
            style.indent
        } else {
            px(0.)
        },
        code_size: code_size(style),
        chip,
        atoms: &atoms,
        caches,
    };
    breaker::shape(&shown.text, runs, &wrap, window)
}

/// The size code is set at among the block's text: the size that gives it the text's x-height. A block in the code face sets it at its own size.
fn code_size(style: &BlockStyle) -> Option<Pixels> {
    (style.family != style::MONO).then(|| style::code_size(style.family, style.size))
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
    ctx: &PillCtx,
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
                let most = px(style::SETTING_KEYS - chips::GAP + chips::text_pad());
                let key = Chip::fitting(window, k, ChipKind::Key, chips::setting(), most);
                let key = key
                    .tall(style.line_height)
                    .at(px(-chips::text_pad()), px(0.));
                out.push(key.of(source.clone()));
                continue;
            }
            _ => continue,
        };
        let colors = super::runs::colors(widget, ctx);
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

/// Where the tags go, and how many rows they add below the text. They fill rows as wide as the text, in order: the first beside the text's last row as drawn when it fits there, 10 px after it, and the others on rows of their own. In a heading each row ends at the right of the column, where Org's tag column puts tags; in a setting each starts after the value or at its left.
fn place_tags(
    chips: &mut [Chip],
    lines: &[Line],
    (left, first_indent, width, column): (Pixels, Pixels, Pixels, bool),
    style: &BlockStyle,
) -> usize {
    let tags: Vec<usize> = (0..chips.len())
        .filter(|&k| matches!(chips[k].kind, ChipKind::Tags(_)))
        .collect();
    if tags.is_empty() {
        return 0;
    }
    let gap = px(chips::GAP);
    let total = |row: &[usize]| {
        row.iter().map(|&k| chips[k].width()).sum::<Pixels>()
            + gap * row.len().saturating_sub(1) as f32
    };
    let mut rows: Vec<Vec<usize>> = vec![Vec::new()];
    for &k in &tags {
        let last = rows.last_mut().expect("a row");
        last.push(k);
        if last.len() > 1 && total(last) > width - left {
            last.pop();
            rows.push(vec![k]);
        }
    }
    let bare = lines.iter().all(|l| l.len == 0) && lines.len() <= 1;
    let (end, y) = match lines.last() {
        Some(l) if !bare => {
            let r = l.rows.len() - 1;
            let row_top = l.top + style.line_height * r as f32;
            (left + l.drawn_right(r) + px(10.), row_top)
        }
        _ => (left + first_indent, px(0.)),
    };
    let totals: Vec<Pixels> = rows.iter().map(|r| total(r)).collect();
    let beside = bare || end + totals[0] <= width;
    let skip = usize::from(!beside);
    for (r, row) in rows.iter().enumerate() {
        let top = y + style.line_height * (r + skip) as f32;
        if column {
            let mut right = width;
            for &k in row.iter().rev() {
                let c = &mut chips[k];
                c.bounds.origin = point(right - c.width(), c.bounds.origin.y + top);
                right -= c.width() + gap;
            }
            continue;
        }
        let mut x = if r == 0 && beside { end } else { left };
        for &k in row {
            let c = &mut chips[k];
            c.bounds.origin = point(x, c.bounds.origin.y + top);
            x += c.width() + gap;
        }
    }
    rows.len() - 1 + skip
}
