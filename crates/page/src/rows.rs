//! Geometry that caret, clicks, Up/Down, Home/End and selection share: where an offset is drawn, which offset a point is nearest, what is under a point, and the ends of the row the caret is on.
use super::layout::{Block, Row, TextLayout};
use crate::chips::ChipKind;
use gpui::{Bounds, Pixels, Point, point, px};
use org_text::{Piece, Widget};
use std::ops::Range;

/// A text offset as the caret stands at it. At a soft wrap one offset ends a row and starts the next; `end` keeps the caret on the first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spot {
    pub at: usize,
    pub end: bool,
}

impl Spot {
    pub fn at(at: usize) -> Self {
        Self { at, end: false }
    }
}

/// The ends of a drawn row in text offsets; `None` where the row ends with its line rather than a soft wrap.
pub struct RowEnds {
    pub start: Option<usize>,
    pub end: Option<usize>,
}

impl TextLayout {
    /// Caret position and height for text offset `at`, on the row it starts.
    pub fn caret(&self, at: usize) -> Option<(Point<Pixels>, Pixels)> {
        self.caret_at(Spot::at(at))
    }

    pub fn caret_at(&self, s: Spot) -> Option<(Point<Pixels>, Pixels)> {
        let g = self.gaps.partition_point(|g| g.source < s.at);
        if let Some(g) = self.gaps.get(g).filter(|g| g.source == s.at) {
            return Some((point(g.left, g.top + g.glyph.0), g.glyph.1));
        }
        let b = self.block_holding(s.at).filter(|b| !b.lines.is_empty())?;
        let d = b.to_shown(s.at);
        let line = &b.lines[b.lines.iter().rposition(|l| l.start <= d).unwrap_or(0)];
        let local = (d - line.start).min(line.len);
        let r = line.row_of(local, s.end);
        let y = line.top + b.style.line_height * r as f32 + b.glyph.0;
        Some((point(b.left + line.x(r, local), b.top + y), b.glyph.1))
    }

    /// The first row whose bottom is below `y`.
    fn row_below(&self, y: Pixels) -> Option<Row> {
        let r = self.row_from(y)?;
        let (top, h) = self.place_of(r);
        if top + h <= y {
            self.next_row(r)
        } else {
            Some(r)
        }
    }

    /// The row nearest to `y`: the one it is in, or the closer of the rows above and below a space between them.
    fn nearest_row(&self, y: Pixels) -> Option<Row> {
        let Some(r) = self.row_below(y) else {
            return self.last_row();
        };
        let (top, _) = self.place_of(r);
        match self.prev_row(r) {
            Some(above) if y < top => {
                let (a, h) = self.place_of(above);
                Some(if y - (a + h) < top - y { above } else { r })
            }
            _ => Some(r),
        }
    }

    /// The offset in `row` nearest to `x`; at a soft wrap, the row's end.
    pub fn spot_in_row(&self, row: Row, x: Pixels) -> Spot {
        let (block, line, r) = match row {
            Row::Gap(k) => return Spot::at(self.gaps[k].source),
            Row::Text { block, line, row } => (block, line, row),
        };
        let b = &self.blocks[block];
        let l = &b.lines[line];
        let i = l.closest(r, x - b.left);
        Spot {
            at: b.to_source(l.start + i),
            end: l.wraps_after(r) && i == l.rows[r].range.end,
        }
    }

    /// Where a point in the page lands: the nearest row, at the offset nearest the pointer, wherever in the page it is.
    pub fn hit_spot(&self, p: Point<Pixels>) -> Spot {
        self.nearest_row(p.y)
            .map_or(Spot::default(), |r| self.spot_in_row(r, p.x))
    }

    /// The text under a point: a character, or a widget whole.
    pub fn char_at(&self, p: Point<Pixels>) -> Option<Range<usize>> {
        if let Some(r) = self.blocks.iter().find_map(|b| chip_source(b, p)) {
            return Some(r);
        }
        self.text_char_at(p, true)
    }

    /// The text actually drawn under a point, without snapping to a nearby row or character.
    pub fn text_char_at(&self, p: Point<Pixels>, nearest: bool) -> Option<Range<usize>> {
        let row = self.nearest_row(p.y)?;
        let (top, height) = self.place_of(row);
        if !nearest && !(top <= p.y && p.y < top + height) {
            return None;
        }
        let Row::Text { block, line, row } = row else {
            return None;
        };
        let b = &self.blocks[block];
        let l = &b.lines[line];
        let x = p.x - b.left;
        let g = if nearest {
            l.grapheme_near(row, x)
        } else {
            l.grapheme_at(row, x)
        }?;
        let (d, len) = (l.start + g.start, g.len());
        b.shown.pieces.iter().find_map(|piece| {
            let shown = piece.shown();
            (shown.start <= d && d < shown.end).then(|| match piece {
                Piece::Text { shown, .. } => {
                    let at = b.source_of(piece).start + d - shown.start;
                    at..at + len
                }
                other => b.source_of(other),
            })
        })
    }

    /// The row the caret at `s` is drawn in.
    pub fn row_of(&self, s: Spot) -> Option<Row> {
        let (p, h) = self.caret_at(s)?;
        let y = p.y + h / 2.;
        let r = self.row_below(y)?;
        let (top, _) = self.place_of(r);
        Some(if y >= top {
            r
        } else {
            self.prev_row(r).unwrap_or(r)
        })
    }

    /// The block whose text holds offset `at`, its ends included.
    pub fn block_holding(&self, at: usize) -> Option<&Block> {
        let k = self.blocks.partition_point(|b| b.source.start <= at);
        let b = &self.blocks[k.checked_sub(1)?];
        (at <= b.source.end).then_some(b)
    }

    /// The blocks that reach into `visible`, top to bottom.
    pub fn blocks_in(&self, visible: &Range<Pixels>) -> &[Block] {
        let first = (self.blocks).partition_point(|b| b.top + b.height < visible.start);
        let end = (self.blocks).partition_point(|b| b.top <= visible.end);
        &self.blocks[first..end.max(first)]
    }

    /// Up or Down from `s`, keeping the column `goal_x`.
    pub fn vertical(&self, s: Spot, goal_x: Pixels, down: bool) -> Option<Spot> {
        let here = self.row_of(s)?;
        let next = if down {
            self.next_row(here)?
        } else {
            self.prev_row(here)?
        };
        let to = self.spot_in_row(next, goal_x);
        Some(self.landing_in_drawer(next, to, down))
    }

    /// `to` in `row`, or, where `row` shows a collapsed drawer, the end it opens from: its first line going down, its last going up, so the caret lands on the line next to where it came from.
    fn landing_in_drawer(&self, row: Row, to: Spot, down: bool) -> Spot {
        let Row::Text { block, .. } = row else {
            return to;
        };
        let b = &self.blocks[block];
        let drawer = b.shown.pieces.iter().find_map(|p| match p {
            Piece::Widget {
                widget: Widget::Properties(_),
                ..
            } => Some(b.source_of(p)),
            _ => None,
        });
        match drawer {
            Some(r) if r.start <= to.at && to.at <= r.end => {
                Spot::at(if down { r.start } else { r.end })
            }
            _ => to,
        }
    }

    /// The soft-wrapped ends of the row the caret at `s` is on.
    pub fn row_ends(&self, s: Spot) -> RowEnds {
        let none = RowEnds {
            start: None,
            end: None,
        };
        let Some(Row::Text { block, line, row }) = self.row_of(s) else {
            return none;
        };
        let b = &self.blocks[block];
        let l = &b.lines[line];
        let range = &l.rows[row].range;
        RowEnds {
            start: (row > 0).then(|| b.to_source(l.start + range.start)),
            end: l.wraps_after(row).then(|| b.to_source(l.start + range.end)),
        }
    }

    /// Rectangles covering text range `r`, row by row, each from the row's own range; a line's end shows a sliver for its newline.
    pub fn selection(&self, r: Range<usize>, visible: &Range<Pixels>) -> Vec<Bounds<Pixels>> {
        if r.is_empty() {
            return Vec::new();
        }
        let rows = self.rows_from(visible.start);
        let mut out = Vec::new();
        for (top, h, row) in rows.take_while(|row| row.0 <= visible.end) {
            let spans = match row {
                Row::Gap(k) => {
                    let g = &self.gaps[k];
                    let on = r.start <= g.source && g.source < r.end;
                    if on {
                        vec![(g.left, g.left + px(6.))]
                    } else {
                        Vec::new()
                    }
                }
                Row::Text { block, line, row } => self.selected_in_row(block, line, row, &r),
            };
            let rect =
                |(a, z): (Pixels, Pixels)| Bounds::from_corners(point(a, top), point(z, top + h));
            out.extend(spans.into_iter().map(rect));
        }
        out
    }

    /// The left and right of each run of a text row that `r` takes in; a line's end adds a sliver for its newline.
    fn selected_in_row(
        &self,
        block: usize,
        line: usize,
        row: usize,
        r: &Range<usize>,
    ) -> Vec<(Pixels, Pixels)> {
        let b = &self.blocks[block];
        let l = &b.lines[line];
        let span = l.rows[row].range.clone();
        let end = b.to_source(l.start + span.end);
        let local = |o: usize| b.to_shown(o).saturating_sub(l.start);
        let (a, z) = (local(r.start).max(span.start), local(r.end).min(span.end));
        let mut out: Vec<(Pixels, Pixels)> = (l.spans(row, a, z).into_iter())
            .map(|(x0, x1)| (b.left + x0, b.left + x1))
            .collect();
        if !l.wraps_after(row) && r.start <= end && end < r.end {
            let x = b.left + l.x(row, span.end);
            out.push((x, x + px(6.)));
        }
        out
    }
}

/// The widget a chip at `p` stands for: a heading's state, priority, or tag, or a setting's key.
fn chip_source(b: &Block, p: Point<Pixels>) -> Option<Range<usize>> {
    let local = p - point(px(0.), b.top);
    let chip = b.chips.iter().find(|c| c.bounds.contains(&local))?;
    let mut widgets = b.shown.pieces.iter().filter_map(|piece| match piece {
        Piece::Widget { widget, .. } => Some((b.source_of(piece), widget)),
        _ => None,
    });
    match chip.kind {
        ChipKind::Todo => widgets.find_map(|(r, w)| matches!(w, Widget::Todo(_)).then_some(r)),
        ChipKind::Priority => {
            widgets.find_map(|(r, w)| matches!(w, Widget::Priority(_)).then_some(r))
        }
        ChipKind::Tags(n) => widgets
            .filter_map(|(r, w)| matches!(w, Widget::Tag(_)).then_some(r))
            .nth(n),
        ChipKind::Key => widgets.find_map(|(r, w)| matches!(w, Widget::Key(_)).then_some(r)),
        _ => None,
    }
}
