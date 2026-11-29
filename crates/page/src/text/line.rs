//! A line of what a block shows, broken into rows; each row knows where
//! every grapheme of its own range is drawn, in either direction.
use gpui::{Pixels, TextRun, px};
use std::ops::Range;

/// A grapheme as drawn in its row: its range, its left edge and width.
#[derive(Clone, Debug)]
pub struct Cluster {
    /// Offsets in the line.
    pub range: Range<usize>,
    /// Left edge, from the row's left.
    pub x: Pixels,
    pub w: Pixels,
    /// Drawn right to left.
    pub rtl: bool,
}

impl Cluster {
    /// Where the caret stands before it, in reading order.
    fn before(&self) -> Pixels {
        if self.rtl { self.x + self.w } else { self.x }
    }

    /// Where the caret stands after it, in reading order.
    fn after(&self) -> Pixels {
        if self.rtl { self.x } else { self.x + self.w }
    }
}

/// A drawn row of a line: its range, its style runs and its graphemes; it is shaped when drawn.
pub struct RowText {
    /// Offsets in the line; the end is the next row's start.
    pub range: Range<usize>,
    /// Left edge, from the block's text column.
    pub x: Pixels,
    pub runs: Vec<TextRun>,
    pub tabs: super::breaker::Tabs,
    /// The row's graphemes in reading order.
    pub clusters: Vec<Cluster>,
}

impl RowText {
    /// Where the caret at line offset `i` stands, from the row's left.
    fn caret_x(&self, i: usize) -> Pixels {
        let k = self.clusters.partition_point(|c| c.range.start < i);
        match (
            self.clusters.get(k),
            k.checked_sub(1).map(|p| &self.clusters[p]),
        ) {
            (Some(c), _) if c.range.start == i => c.before(),
            (_, Some(p)) => p.after(),
            (Some(c), None) => c.before(),
            (None, None) => px(0.),
        }
    }

    /// The grapheme under `x`, from the row's left, if any.
    fn under(&self, x: Pixels) -> Option<&Cluster> {
        let c = self.clusters.iter().filter(|c| c.w > px(0.));
        c.into_iter().find(|c| c.x <= x && x < c.x + c.w)
    }

    /// The offset nearest `x`, from the row's left.
    fn nearest(&self, x: Pixels) -> usize {
        if let Some(c) = self.under(x) {
            let left = x < c.x + c.w / 2.;
            return if left == c.rtl {
                c.range.end
            } else {
                c.range.start
            };
        }
        let drawn = self.clusters.iter().filter(|c| c.w > px(0.));
        let edge = if x < px(0.) {
            drawn
                .min_by(|a, b| super::measure::cmp(a.x, b.x))
                .map(|c| (c, true))
        } else {
            drawn
                .max_by(|a, b| super::measure::cmp(a.x + a.w, b.x + b.w))
                .map(|c| (c, false))
        };
        match edge {
            Some((c, true)) if !c.rtl => self.range.start,
            Some((c, false)) if !c.rtl => self.range.end,
            Some((c, left)) if left == c.rtl => c.range.end,
            Some((c, _)) => c.range.start,
            None if x < px(0.) => self.range.start,
            None => self.range.end,
        }
    }
}

/// A line of shown text, without its newline.
pub struct Line {
    /// Shown offset of the line's start in the block.
    pub start: usize,
    pub len: usize,
    /// Top, from the block's top.
    pub top: Pixels,
    pub rows: Vec<RowText>,
}

impl Line {
    /// The row that shows line offset `i`; where one row ends and the next starts, `end` takes the upper row.
    pub fn row_of(&self, i: usize, end: bool) -> usize {
        let last = self.rows.len() - 1;
        let n = self.rows.partition_point(|r| r.range.end <= i).min(last);
        if end && n > 0 && self.rows[n].range.start == i {
            n - 1
        } else {
            n
        }
    }

    /// Where line offset `i` is drawn in row `r`, from the text column.
    pub fn x(&self, r: usize, i: usize) -> Pixels {
        let row = &self.rows[r];
        row.x + row.caret_x(i.clamp(row.range.start, row.range.end))
    }

    /// The line offset in row `r` nearest to `x`.
    pub fn closest(&self, r: usize, x: Pixels) -> usize {
        let row = &self.rows[r];
        row.nearest(x - row.x)
    }

    /// The grapheme of row `r` under `x`, or the one drawn nearest it.
    pub fn grapheme_near(&self, r: usize, x: Pixels) -> Option<Range<usize>> {
        let row = &self.rows[r];
        let x = x - row.x;
        let distance = |c: &&Cluster| {
            let d = if x < c.x { c.x - x } else { x - (c.x + c.w) };
            d.max(px(0.))
        };
        let drawn = row.clusters.iter().filter(|c| c.w > px(0.));
        let near = drawn.min_by(|a, b| super::measure::cmp(distance(a), distance(b)));
        near.map(|c| c.range.clone())
    }

    /// The left and right of each run of row `r` that `a..b` takes in.
    pub fn spans(&self, r: usize, a: usize, b: usize) -> Vec<(Pixels, Pixels)> {
        let row = &self.rows[r];
        let mut parts: Vec<(Pixels, Pixels)> = row
            .clusters
            .iter()
            .filter(|c| a <= c.range.start && c.range.end <= b && c.w > px(0.))
            .map(|c| (row.x + c.x, row.x + c.x + c.w))
            .collect();
        parts.sort_by(|p, q| super::measure::cmp(p.0, q.0));
        let mut out: Vec<(Pixels, Pixels)> = Vec::new();
        for (l, rt) in parts {
            match out.last_mut() {
                Some(last) if l <= last.1 + px(0.5) => last.1 = last.1.max(rt),
                _ => out.push((l, rt)),
            }
        }
        out
    }

    /// Whether row `r` ends at a soft wrap, not with the line.
    pub fn wraps_after(&self, r: usize) -> bool {
        r + 1 < self.rows.len()
    }
}
