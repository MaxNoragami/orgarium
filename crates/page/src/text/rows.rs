//! Geometry that caret, clicks, Up/Down, Home/End and selection share:
//! where an offset is drawn, which offset a point is nearest, what is
//! under a point, and the ends of the row the caret is on.
use super::layout::{Block, Row, TextLayout};
use crate::chips::ChipKind;
use crate::layout::row_starts;
use gpui::{Pixels, Point, point, px};
use org_text::{Piece, Widget};
use std::ops::Range;

/// A text offset as the caret stands at it. At a soft wrap one offset
/// ends a row and starts the next; `end` keeps the caret on the first.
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

/// The ends of a drawn row in text offsets; `None` where the row ends
/// with its line rather than a soft wrap.
pub struct RowEnds {
    pub start: Option<usize>,
    pub end: Option<usize>,
}

impl TextLayout {
    /// Caret position and height for text offset `at`.
    pub fn caret(&self, at: usize) -> Option<(Point<Pixels>, Pixels)> {
        self.caret_at(Spot::at(at))
    }

    pub fn caret_at(&self, s: Spot) -> Option<(Point<Pixels>, Pixels)> {
        if let Some(g) = self.gaps.iter().find(|g| g.source == s.at) {
            return Some((point(px(0.), g.top + g.glyph.0), g.glyph.1));
        }
        let b = self
            .blocks
            .iter()
            .find(|b| b.source.start <= s.at && s.at <= b.source.end && !b.lines.is_empty())?;
        let d = b.shown.to_shown(s.at);
        let k = b.lines.iter().rposition(|l| l.start <= d).unwrap_or(0);
        let line = &b.lines[k];
        let local = (d - line.start).min(line.wrapped.len());
        let starts = row_starts(&line.wrapped);
        if !s.end
            && let Some(r) = starts.iter().position(|&x| x == local && x > 0)
        {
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

    /// The row nearest to `y`: the one it is in, or the closer of the
    /// rows above and below a space between them.
    fn nearest_row(&self, y: Pixels) -> Option<usize> {
        let rows = self.rows();
        let i = rows.partition_point(|(top, h, _)| *top + *h <= y);
        match rows.get(i) {
            None => rows.len().checked_sub(1),
            Some((top, _, _)) if y >= *top || i == 0 => Some(i),
            Some((top, _, _)) => {
                let (above, h, _) = rows[i - 1];
                Some(if y - (above + h) < *top - y { i - 1 } else { i })
            }
        }
    }

    /// Which wrapped row of its line a text row is, and where each starts.
    fn wrapped(&self, block: usize, line: usize, y: Pixels) -> (usize, Vec<usize>) {
        let b = &self.blocks[block];
        let l = &b.lines[line];
        let r = ((y - l.top) / b.style.line_height).round() as usize;
        (r, row_starts(&l.wrapped))
    }

    /// The offset in `row` nearest to `x`; at a soft wrap, the row's end.
    pub fn spot_in_row(&self, row: Row, x: Pixels) -> Spot {
        let (block, line, y) = match row {
            Row::Gap(k) => return Spot::at(self.gaps[k].source),
            Row::Text { block, line, y } => (block, line, y),
        };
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
        let (r, starts) = self.wrapped(block, line, y);
        let end = starts.get(r + 1) == Some(&i) && i > starts[r];
        Spot {
            at: b.shown.to_source(l.start + i),
            end,
        }
    }

    /// The text offset in `row` nearest to `x`.
    pub fn offset_in_row(&self, row: Row, x: Pixels) -> usize {
        self.spot_in_row(row, x).at
    }

    /// Where a point in the page lands: the nearest row, at the offset
    /// nearest the pointer, wherever in the page it is.
    pub fn hit_spot(&self, p: Point<Pixels>) -> Spot {
        self.nearest_row(p.y)
            .map_or(Spot::default(), |n| self.spot_in_row(self.rows()[n].2, p.x))
    }

    pub fn hit(&self, p: Point<Pixels>) -> usize {
        self.hit_spot(p).at
    }

    /// The text under a point: a character, or a widget whole.
    pub fn char_at(&self, p: Point<Pixels>) -> Option<Range<usize>> {
        if let Some(r) = self.blocks.iter().find_map(|b| chip_source(b, p)) {
            return Some(r);
        }
        let Row::Text { block, line, y } = self.rows()[self.nearest_row(p.y)?].2 else {
            return None;
        };
        let b = &self.blocks[block];
        let l = &b.lines[line];
        let local = point(p.x - b.left, y - l.top + b.style.line_height / 2.);
        let text = &b.shown.text;
        let d = match l.wrapped.index_for_position(local, b.style.line_height) {
            Ok(i) => l.start + i,
            Err(i) if local.x > px(0.) => {
                let (r, starts) = self.wrapped(block, line, y);
                let i = l.start + i;
                let row_start = l.start + starts[r];
                text[row_start..i].char_indices().next_back()?.0 + row_start
            }
            Err(i) => l.start + i,
        };
        let len = text[d..].chars().next().map_or(0, char::len_utf8);
        b.shown.pieces.iter().find_map(|piece| {
            let shown = piece.shown();
            (shown.start <= d && d < shown.end).then(|| match piece {
                Piece::Text { source, shown } => {
                    let at = source.start + d - shown.start;
                    at..at + len
                }
                other => other.source(),
            })
        })
    }

    /// The row index the caret at `s` is drawn in.
    pub fn row_of(&self, s: Spot) -> Option<usize> {
        let (p, h) = self.caret_at(s)?;
        let y = p.y + h / 2.;
        let rows = self.rows();
        rows.iter()
            .position(|(top, rh, _)| y >= *top && y < *top + *rh)
            .or_else(|| {
                rows.iter()
                    .position(|(top, _, _)| *top > y)
                    .map(|n| n.saturating_sub(1))
            })
    }

    /// Up or Down from `s`, keeping the column `goal_x`.
    pub fn vertical(&self, s: Spot, goal_x: Pixels, down: bool) -> Option<Spot> {
        let here = self.row_of(s)?;
        let next = if down { here + 1 } else { here.checked_sub(1)? };
        let (_, _, row) = self.rows().get(next)?;
        Some(self.spot_in_row(*row, goal_x))
    }

    /// The soft-wrapped ends of the row the caret at `s` is on.
    pub fn row_ends(&self, s: Spot) -> RowEnds {
        let none = RowEnds {
            start: None,
            end: None,
        };
        let Some(Row::Text { block, line, y }) = self.row_of(s).map(|n| self.rows()[n].2) else {
            return none;
        };
        let b = &self.blocks[block];
        let l = &b.lines[line];
        let (r, starts) = self.wrapped(block, line, y);
        RowEnds {
            start: (r > 0).then(|| b.shown.to_source(l.start + starts[r])),
            end: starts.get(r + 1).map(|&e| b.shown.to_source(l.start + e)),
        }
    }
}

/// The widget a heading's chip at `p` stands for.
fn chip_source(b: &Block, p: Point<Pixels>) -> Option<Range<usize>> {
    let local = p - point(px(0.), b.top);
    let chip = b.chips.iter().find(|c| c.bounds.contains(&local))?;
    let mut widgets = b.shown.pieces.iter().filter_map(|piece| match piece {
        Piece::Widget { source, widget, .. } => Some((source.clone(), widget)),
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
        _ => None,
    }
}
