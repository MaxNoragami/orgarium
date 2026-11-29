//! The page laid out from the note's text: each block's shown text
//! shaped into rows, blank lines as rows of their own, and the geometry
//! that caret, clicks, Up/Down and selection share.
use crate::chips::{self, Chip, ChipKind};
use crate::layout::{Gutter, Line, PAD_TOP, QUOTE_INDENT, QuoteSpan};
use crate::markers::Marker;
use crate::style::{self, BlockStyle};
use gpui::{Hsla, Pixels, Point, SharedString, Window, point, px};
use org_model::{BlockKind, Document};
use org_text::{Note, Reveal, Shown, Widget};
use std::ops::Range;
use std::sync::Arc;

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

/// A blank line: a row where the caret can be, at `source`.
pub struct Gap {
    pub source: usize,
    pub top: Pixels,
    pub height: Pixels,
    pub glyph: (Pixels, Pixels),
}

#[derive(Default)]
pub struct TextLayout {
    pub blocks: Vec<Block>,
    pub gaps: Vec<Gap>,
    pub quotes: Vec<QuoteSpan>,
    pub height: Pixels,
    pub width: Pixels,
    pub revealed: Reveal,
    revision: u64,
    doc: Arc<Document>,
    today: chrono::NaiveDate,
    rows: Vec<(Pixels, Pixels, Row)>,
}

/// A row as drawn: in a block's line, or a blank line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Row {
    Text {
        block: usize,
        line: usize,
        y: Pixels,
    },
    Gap(usize),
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

/// Blank lines from `from` up to `to` (exclusive), each an offset.
fn blank_lines(text: &str, from: usize, to: usize) -> impl Iterator<Item = usize> + '_ {
    text[from..to].split_inclusive('\n').scan(from, |at, s| {
        let start = *at;
        *at += s.len();
        Some(start)
    })
}

impl TextLayout {
    pub fn matches_source(&self, note: &Note) -> bool {
        self.revision == note.revision()
    }

    pub fn update(&mut self, note: &Note, reveal: &Reveal, width: Pixels, window: &Window) {
        let today = chrono::Local::now().date_naive();
        let same_style = self.width == width && self.today == today;
        let same_source = self.matches_source(note);
        if same_style && same_source && self.revealed == *reveal {
            return;
        }
        let mut candidates = super::reuse::candidates(
            std::mem::take(&mut self.blocks),
            if same_style { &self.doc.blocks } else { &[] },
            &note.doc().blocks,
            same_style && same_source,
        );
        self.gaps.clear();
        self.quotes.clear();
        let text = note.text();
        let mut y = px(PAD_TOP);
        let mut prev_end = 0;
        let mut open: Vec<Pixels> = Vec::new();
        let paragraph = style::block_style(&BlockKind::Paragraph(Default::default()));
        let gap = paragraph.line_height;
        let body = glyph(&paragraph, gap, window);
        for (i, block, source) in note.blocks() {
            for at in blank_lines(text, prev_end, source.start) {
                self.gaps.push(Gap {
                    source: at,
                    top: y,
                    height: gap,
                    glyph: body,
                });
                y += gap;
            }
            if let BlockKind::End(_) = block.kind
                && let Some(top) = open.pop()
            {
                self.quotes.push(QuoteSpan {
                    top,
                    bottom: y,
                    x: px(QUOTE_INDENT * open.len() as f32),
                    callout: false,
                });
            }
            let depth = open.len();
            let mut b = candidates
                .next()
                .flatten()
                .and_then(|b| b.reuse(&source, depth, &self.revealed, reveal))
                .unwrap_or_else(|| shape(note, i, reveal, depth, width, today, window));
            y += b.style.above;
            b.top = y;
            if let BlockKind::Begin(_) = block.kind {
                open.push(y);
            }
            y += b.height;
            if b.boxed {
                y += px(12.);
            }
            prev_end = (source.end + 1).min(text.len());
            self.blocks.push(b);
        }
        // A blank row for each trailing line and one to write on at EOF.
        let eof = (text.is_empty() || text.ends_with('\n')).then_some(text.len());
        for at in blank_lines(text, prev_end, text.len()).chain(eof) {
            self.gaps.push(Gap {
                source: at,
                top: y,
                height: gap,
                glyph: body,
            });
            y += gap;
        }
        self.height = y + px(160.);
        self.width = width;
        self.today = today;
        self.revision = note.revision();
        self.doc = note.doc_snapshot();
        self.revealed.clone_from(reveal);
        self.rows = self.build_rows();
    }

    /// Rows top to bottom.
    pub fn rows(&self) -> &[(Pixels, Pixels, Row)] {
        &self.rows
    }

    fn build_rows(&self) -> Vec<(Pixels, Pixels, Row)> {
        let mut rows: Vec<(Pixels, Pixels, Row)> = Vec::new();
        for (k, b) in self.blocks.iter().enumerate() {
            for (n, line) in b.lines.iter().enumerate() {
                let h = b.style.line_height;
                let count = line.wrapped.wrap_boundaries().len() + 1;
                for r in 0..count {
                    let top = b.top + line.top + h * r as f32;
                    rows.push((
                        top,
                        h,
                        Row::Text {
                            block: k,
                            line: n,
                            y: top - b.top,
                        },
                    ));
                }
            }
        }
        for (k, g) in self.gaps.iter().enumerate() {
            rows.push((g.top, g.height, Row::Gap(k)));
        }
        rows.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        rows
    }

    /// Caret position and height for text offset `at`.
    pub fn caret(&self, at: usize) -> Option<(Point<Pixels>, Pixels)> {
        if let Some(g) = self.gaps.iter().find(|g| g.source == at) {
            return Some((point(px(0.), g.top + g.glyph.0), g.glyph.1));
        }
        let b = self
            .blocks
            .iter()
            .find(|b| b.source.start <= at && at <= b.source.end && !b.lines.is_empty())?;
        let d = b.shown.to_shown(at);
        let k = b.lines.iter().rposition(|l| l.start <= d).unwrap_or(0);
        let line = &b.lines[k];
        let local = (d - line.start).min(line.wrapped.len());
        // At a wrap the offset ends one row and starts the next; the caret
        // goes to the start of the next, where typing would appear.
        let starts = crate::layout::row_starts(&line.wrapped);
        if let Some(r) = starts.iter().position(|&s| s == local && s > 0) {
            let y = b.style.line_height * r as f32;
            return Some((point(b.left, b.top + line.top + y + b.glyph.0), b.glyph.1));
        }
        let p = line
            .wrapped
            .position_for_index(local, b.style.line_height)?;
        Some((
            point(b.left + p.x, b.top + line.top + p.y + b.glyph.0),
            b.glyph.1,
        ))
    }

    /// The text offset in `row` nearest to `x`.
    pub fn offset_in_row(&self, row: Row, x: Pixels) -> usize {
        match row {
            Row::Gap(k) => self.gaps[k].source,
            Row::Text { block, line, y } => {
                let b = &self.blocks[block];
                let l = &b.lines[line];
                // The middle of the row: its top edge is also the row above's.
                let local = point(x - b.left, y - l.top + b.style.line_height / 2.);
                let i = match l
                    .wrapped
                    .closest_index_for_position(local, b.style.line_height)
                {
                    Ok(i) | Err(i) => i,
                };
                b.shown.to_source(l.start + i)
            }
        }
    }

    /// The text offset at a point in the page.
    pub fn hit(&self, p: Point<Pixels>) -> usize {
        let rows = self.rows();
        let i = rows.partition_point(|(top, h, _)| *top + *h <= p.y);
        let row = rows.get(i).or(rows.last()).map(|r| r.2);
        row.map_or(0, |r| self.offset_in_row(r, p.x))
    }

    /// Up or Down from text offset `at`, keeping the column `goal_x`.
    pub fn vertical(&self, at: usize, goal_x: Pixels, down: bool) -> Option<usize> {
        let (p, h) = self.caret(at)?;
        let y = p.y + h / 2.;
        let rows = self.rows();
        let here = rows
            .iter()
            .position(|(top, rh, _)| y >= *top && y < *top + *rh)
            .or_else(|| {
                rows.iter()
                    .position(|(top, _, _)| *top > y)
                    .map(|n| n.saturating_sub(1))
            })?;
        let next = if down { here + 1 } else { here.checked_sub(1)? };
        let (_, _, row) = rows.get(next)?;
        Some(self.offset_in_row(*row, goal_x))
    }
}

/// Where the caret stands in a row of `style` that is `line_height`
/// tall: its top offset and its height, from the font's metrics.
fn glyph(style: &BlockStyle, line_height: Pixels, window: &Window) -> (Pixels, Pixels) {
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
fn shape(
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
    let (lines, top) = shape_lines(&shown, &runs, &style, wrap, window);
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
