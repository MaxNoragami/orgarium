//! Geometry that caret, clicks, Up/Down, Home/End and selection share:
//! where an offset is drawn, which offset a point is nearest, what is
//! under a point, and the ends of the row the caret is on.
use super::layout::{Block, Row, TextLayout};
use crate::chips::ChipKind;
use gpui::{Bounds, Pixels, Point, point, px, size};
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
        let line = &b.lines[b.lines.iter().rposition(|l| l.start <= d).unwrap_or(0)];
        let local = (d - line.start).min(line.len);
        let r = line.row_of(local, s.end);
        let y = line.top + b.style.line_height * r as f32 + b.glyph.0;
        Some((point(b.left + line.x(r, local), b.top + y), b.glyph.1))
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
            at: b.shown.to_source(l.start + i),
            end: l.wraps_after(r) && i == l.rows[r].range.end,
        }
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
        let Row::Text { block, line, row } = self.rows()[self.nearest_row(p.y)?].2 else {
            return None;
        };
        let b = &self.blocks[block];
        let l = &b.lines[line];
        let x = p.x - b.left;
        let text = &b.shown.text;
        let span = &l.rows[row];
        let i = match l.index_at(row, x) {
            Some(i) => i,
            None if x > span.x => {
                let row_text = &text[l.start + span.range.start..l.start + span.range.end];
                span.range.start + row_text.char_indices().next_back()?.0
            }
            None => span.range.start,
        };
        let d = l.start + i;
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
        let Some(Row::Text { block, line, row }) = self.row_of(s).map(|n| self.rows()[n].2) else {
            return none;
        };
        let b = &self.blocks[block];
        let l = &b.lines[line];
        let range = &l.rows[row].range;
        RowEnds {
            start: (row > 0).then(|| b.shown.to_source(l.start + range.start)),
            end: l
                .wraps_after(row)
                .then(|| b.shown.to_source(l.start + range.end)),
        }
    }

    /// Rectangles covering text range `r`, row by row, each from the
    /// row's own range; a line's end shows a sliver for its newline.
    pub fn selection(&self, r: Range<usize>, visible: &Range<Pixels>) -> Vec<Bounds<Pixels>> {
        if r.is_empty() {
            return Vec::new();
        }
        let rows = self.rows();
        let first = rows.partition_point(|(top, h, _)| *top + *h < visible.start);
        let visible = rows[first..].iter().take_while(|row| row.0 <= visible.end);
        visible
            .filter_map(|&(top, h, row)| match row {
                Row::Gap(k) => {
                    let at = self.gaps[k].source;
                    (r.start <= at && at < r.end)
                        .then(|| Bounds::new(point(px(0.), top), size(px(6.), h)))
                }
                Row::Text { block, line, row } => {
                    let (a, z) = self.selected_in_row(block, line, row, &r)?;
                    Some(Bounds::from_corners(point(a, top), point(z, top + h)))
                }
            })
            .collect()
    }

    /// The left and right of what `r` takes in a text row, if anything.
    fn selected_in_row(
        &self,
        block: usize,
        line: usize,
        row: usize,
        r: &Range<usize>,
    ) -> Option<(Pixels, Pixels)> {
        let b = &self.blocks[block];
        let l = &b.lines[line];
        let span = l.rows[row].range.clone();
        let start = b.shown.to_source(l.start + span.start);
        let end = b.shown.to_source(l.start + span.end);
        let (s, e) = (r.start.max(start), r.end.min(end));
        let newline = !l.wraps_after(row) && r.start <= end && end < r.end;
        if s > e || (s == e && !newline) {
            return None;
        }
        let x = |o: usize| {
            let local = b.shown.to_shown(o).saturating_sub(l.start);
            b.left + l.x(row, local)
        };
        let right = if newline { x(e) + px(6.) } else { x(e) };
        Some((x(s), right.max(x(s))))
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
