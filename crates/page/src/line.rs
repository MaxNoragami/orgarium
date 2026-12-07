//! A line of what a block shows, broken into rows; each row knows where every grapheme of its own range is drawn, in either direction.
use gpui::{Pixels, ShapedLine, px};
use std::ops::Range;

/// A grapheme as drawn in its row: its range, its left edge and width.
#[derive(Clone, Debug)]
pub struct Cluster {
    /// Offsets in the line.
    pub range: Range<usize>,
    /// Left edge, from the block's text column.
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

/// A piece of a row shaped on its own: a hung prefix, or the row's text.
pub struct Segment {
    /// Offsets in the line.
    pub range: Range<usize>,
    /// Left edge, from the block's text column.
    pub x: Pixels,
    /// How far below the row's top it is drawn, so its baseline meets the row's when it is set at another size.
    pub drop: Pixels,
    pub shaped: ShapedLine,
    /// The colors of the runs it was shaped with, recorded in a build with the `probes` feature.
    #[cfg_attr(not(feature = "probes"), expect(dead_code))]
    pub inks: Inks,
}

/// Each run's length and color, as a segment was shaped with them; nothing in a build without the `probes` feature.
#[cfg(feature = "probes")]
pub type Inks = Vec<(usize, gpui::Hsla)>;
/// Each run's length and color, as a segment was shaped with them; nothing in a build without the `probes` feature.
#[cfg(not(feature = "probes"))]
pub type Inks = ();

/// The colors of `runs`, kept for a segment shaped with them.
#[cfg(feature = "probes")]
pub fn inks_of(runs: &[gpui::TextRun]) -> Inks {
    runs.iter().map(|r| (r.len, r.color)).collect()
}

/// The colors of `runs`, kept for a segment shaped with them: nothing here.
#[cfg(not(feature = "probes"))]
pub fn inks_of(_: &[gpui::TextRun]) -> Inks {}

/// An underline or a strike over a range of a row, drawn by the page at one height across the row's segments.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    /// Offsets in the line.
    pub range: Range<usize>,
    pub underline: Option<gpui::UnderlineStyle>,
    pub strike: Option<gpui::StrikethroughStyle>,
}

/// A drawn row of a line: its range, the shaped segments that paint it, and its graphemes as those segments place them.
pub struct RowText {
    /// Offsets in the line; the end is the next row's start.
    pub range: Range<usize>,
    /// Where the drawn text ends: before the spaces a soft-wrapped row ends with, and before a carriage return.
    pub ink: usize,
    pub segments: Vec<Segment>,
    /// The row's graphemes in reading order; those past `ink` take no width.
    pub clusters: Vec<Cluster>,
    /// Its underlines and strikes.
    pub strokes: Vec<Stroke>,
    /// The ascent and descent its segments sit on, one baseline for all.
    pub metrics: (Pixels, Pixels),
    /// Left edge where this row's text starts, from the block's text column (non-zero after TODO/priority chips or on indented wrapped code rows).
    pub start_x: Pixels,
}

impl RowText {
    /// Where `stroke` is drawn across the row, from the text column: its graphemes' extents, joined where they touch.
    pub fn stroke_spans(&self, stroke: &Stroke) -> Vec<(Pixels, Pixels)> {
        let inside = |c: &&Cluster| {
            c.w > px(0.) && stroke.range.start <= c.range.start && c.range.end <= stroke.range.end
        };
        let mut spans: Vec<(Pixels, Pixels)> = self
            .clusters
            .iter()
            .filter(inside)
            .map(|c| (c.x, c.x + c.w))
            .collect();
        spans.sort_by(|a, b| super::measure::cmp(a.0, b.0));
        let mut out: Vec<(Pixels, Pixels)> = Vec::new();
        for (a, b) in spans {
            match out.last_mut() {
                Some(last) if a <= last.1 + px(0.5) => last.1 = last.1.max(b),
                _ => out.push((a, b)),
            }
        }
        out
    }

    /// Baseline of this row from its top, as GPUI paints its segments in `line_height`.
    pub fn baseline(&self, line_height: Pixels) -> Pixels {
        let (ascent, descent) = self.metrics;
        (line_height - ascent - descent) / 2. + ascent
    }

    /// How far below the row's top an underline, or else a strike, is drawn in a row `line_height` tall, as GPUI places them for one shaped line.
    pub fn stroke_y(&self, line_height: Pixels, underline: bool) -> Pixels {
        let (ascent, descent) = self.metrics;
        let top = (line_height - ascent - descent) / 2.;
        if underline {
            top + ascent + descent * 0.618
        } else {
            (ascent * 0.5 + top + ascent) * 0.5
        }
    }

    /// Where the caret at line offset `i` stands, from the text column; past the ink, at the ink.
    fn caret_x(&self, i: usize) -> Pixels {
        let i = i.min(self.ink);
        let k = self.clusters.partition_point(|c| c.range.start < i);
        match (
            self.clusters.get(k),
            k.checked_sub(1).map(|p| &self.clusters[p]),
        ) {
            (Some(c), _) if c.range.start == i => c.before(),
            (_, Some(p)) => p.after(),
            (Some(c), None) => c.before(),
            (None, None) => self.start_x,
        }
    }

    /// The grapheme under `x`, from the text column, if any.
    fn under(&self, x: Pixels) -> Option<&Cluster> {
        let c = self.clusters.iter().filter(|c| c.w > px(0.));
        c.into_iter().find(|c| c.x <= x && x < c.x + c.w)
    }

    /// The offset nearest `x`, from the text column.
    fn nearest(&self, x: Pixels) -> usize {
        if let Some(c) = self.under(x) {
            let left = x < c.x + c.w / 2.;
            return if left == c.rtl {
                c.range.end
            } else {
                c.range.start
            };
        }
        let drawn = || self.clusters.iter().filter(|c| c.w > px(0.));
        let leftmost = drawn().min_by(|a, b| super::measure::cmp(a.x, b.x));
        let edge = match leftmost {
            Some(c) if x < c.x => Some((c, true)),
            _ => drawn()
                .max_by(|a, b| super::measure::cmp(a.x + a.w, b.x + b.w))
                .map(|c| (c, false)),
        };
        match edge {
            Some((c, true)) if !c.rtl => self.range.start,
            Some((c, false)) if !c.rtl => self.range.end,
            Some((c, left)) if left == c.rtl => c.range.end,
            Some((c, _)) => c.range.start,
            None => self.range.start,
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
    pub rows: std::sync::Arc<Vec<RowText>>,
    /// What the rows are kept under between layouts.
    pub key: u64,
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
        row.caret_x(i.clamp(row.range.start, row.range.end))
    }

    /// Where the ink of row `r` ends on the right, from the text column, in whichever direction it runs.
    pub fn drawn_right(&self, r: usize) -> Pixels {
        let clusters = self.rows[r].clusters.iter();
        clusters.map(|c| c.x + c.w).fold(px(0.), Pixels::max)
    }

    /// The line offset in row `r` nearest to `x`.
    pub fn closest(&self, r: usize, x: Pixels) -> usize {
        let row = &self.rows[r];
        row.nearest(x)
    }

    /// The grapheme of row `r` under `x`, or the one drawn nearest it.
    pub fn grapheme_near(&self, r: usize, x: Pixels) -> Option<Range<usize>> {
        let row = &self.rows[r];
        let distance = |c: &&Cluster| {
            let d = if x < c.x { c.x - x } else { x - (c.x + c.w) };
            d.max(px(0.))
        };
        let drawn = row.clusters.iter().filter(|c| c.w > px(0.));
        let near = drawn.min_by(|a, b| super::measure::cmp(distance(a), distance(b)));
        near.map(|c| c.range.clone())
    }

    pub fn grapheme_at(&self, r: usize, x: Pixels) -> Option<Range<usize>> {
        self.rows[r].under(x).map(|c| c.range.clone())
    }

    /// The left and right of each run of row `r` that `a..b` takes in.
    pub fn spans(&self, r: usize, a: usize, b: usize) -> Vec<(Pixels, Pixels)> {
        let row = &self.rows[r];
        let mut parts: Vec<(Pixels, Pixels)> = row
            .clusters
            .iter()
            .filter(|c| a <= c.range.start && c.range.end <= b && c.w > px(0.))
            .map(|c| (c.x, c.x + c.w))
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
