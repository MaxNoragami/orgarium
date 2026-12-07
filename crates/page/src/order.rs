//! The page's rows in order down the page, found from the blocks and the blank lines where they are, so an edit leaves no list of rows to rebuild.
use super::layout::{Block, Row, TextLayout};
use super::line::Line;
use gpui::Pixels;
use std::ops::Range;

impl TextLayout {
    /// Where `row` is down the page, and how tall.
    pub fn place_of(&self, row: Row) -> (Pixels, Pixels) {
        #[cfg(feature = "probes")]
        self.looked.set(self.looked.get() + 1);
        match row {
            Row::Gap(k) => (self.gaps[k].top, self.gaps[k].height),
            Row::Text { block, line, row } => {
                let b = &self.blocks[block];
                (super::relay::row_top(b, line, row), b.style.line_height)
            }
        }
    }

    /// The first row of block `k` or of a block below it.
    fn first_in(&self, k: usize) -> Option<Row> {
        let k = k + self.blocks[k..].iter().position(|b| !b.lines.is_empty())?;
        let line = self.blocks[k]
            .lines
            .iter()
            .position(|l| !l.rows.is_empty())?;
        Some(Row::Text {
            block: k,
            line,
            row: 0,
        })
    }

    /// The last row of block `k` or of a block above it.
    fn last_in(&self, k: usize) -> Option<Row> {
        let k = self.blocks[..=k]
            .iter()
            .rposition(|b| !b.lines.is_empty())?;
        let lines = &self.blocks[k].lines;
        let line = lines.iter().rposition(|l| !l.rows.is_empty())?;
        Some(Row::Text {
            block: k,
            line,
            row: lines[line].rows.len() - 1,
        })
    }

    /// Of two rows that may be missing, the higher on the page, or with `low`, the lower.
    fn pick(&self, a: Option<Row>, b: Option<Row>, low: bool) -> Option<Row> {
        match (a, b) {
            (Some(a), Some(b)) => {
                let higher = self.place_of(a).0 <= self.place_of(b).0;
                Some(if higher != low { a } else { b })
            }
            (a, b) => a.or(b),
        }
    }

    /// The row below `row`.
    pub fn next_row(&self, row: Row) -> Option<Row> {
        let (block, gap) = match row {
            Row::Text { block, line, row } => {
                let lines = &self.blocks[block].lines;
                if row + 1 < lines[line].rows.len() {
                    return Some(Row::Text {
                        block,
                        line,
                        row: row + 1,
                    });
                }
                if let Some(n) = lines[line + 1..].iter().position(|l| !l.rows.is_empty()) {
                    let line = line + 1 + n;
                    return Some(Row::Text {
                        block,
                        line,
                        row: 0,
                    });
                }
                let top = self.blocks[block].top;
                (block + 1, self.gaps.partition_point(|g| g.top <= top))
            }
            Row::Gap(k) => {
                let top = self.gaps[k].top;
                (self.blocks.partition_point(|b| b.top <= top), k + 1)
            }
        };
        let block = (block < self.blocks.len())
            .then(|| self.first_in(block))
            .flatten();
        let gap = (gap < self.gaps.len()).then_some(Row::Gap(gap));
        self.pick(block, gap, false)
    }

    /// The row above `row`.
    pub fn prev_row(&self, row: Row) -> Option<Row> {
        let (block, gap) = match row {
            Row::Text { block, line, row } => {
                let lines = &self.blocks[block].lines;
                if row > 0 {
                    return Some(Row::Text {
                        block,
                        line,
                        row: row - 1,
                    });
                }
                if let Some(line) = lines[..line].iter().rposition(|l| !l.rows.is_empty()) {
                    let row = lines[line].rows.len() - 1;
                    return Some(Row::Text { block, line, row });
                }
                let top = self.blocks[block].top;
                (
                    block.checked_sub(1),
                    self.gaps.partition_point(|g| g.top < top),
                )
            }
            Row::Gap(k) => {
                let top = self.gaps[k].top;
                (
                    self.blocks.partition_point(|b| b.top < top).checked_sub(1),
                    k,
                )
            }
        };
        let block = block.and_then(|k| self.last_in(k));
        let gap = gap.checked_sub(1).map(Row::Gap);
        self.pick(block, gap, true)
    }

    /// The first row whose bottom is at or below `y`.
    pub fn row_from(&self, y: Pixels) -> Option<Row> {
        let k = self.blocks.partition_point(|b| b.top + b.height < y);
        let text = (k..self.blocks.len()).find_map(|k| {
            let (line, rows) = self.lines_in(&self.blocks[k], y..Pixels::MAX).next()?;
            Some(Row::Text {
                block: k,
                line,
                row: rows.start,
            })
        });
        let g = self.gaps.partition_point(|g| g.top + g.height < y);
        let gap = (g < self.gaps.len()).then_some(Row::Gap(g));
        self.pick(text, gap, false)
    }

    /// The lines of block `b` with rows that reach into `visible`, each with those rows, found by halving: the rows of a block lie in order down the page.
    pub fn lines_in<'a>(
        &'a self,
        b: &'a Block,
        visible: Range<Pixels>,
    ) -> impl Iterator<Item = (usize, Range<usize>)> + 'a {
        let (h, start, end) = (b.style.line_height, visible.start, visible.end);
        let top = move |line: &Line, r: usize| b.top + line.top + h * r as f32;
        let lines = &b.lines;
        let below = move |line: &Line, r: usize| top(line, r) + h >= start;
        let past = move |line: &Line, r: usize| top(line, r) > end;
        let first = self.first(lines.len(), |j| {
            let l = &lines[j];
            l.rows.is_empty() && top(l, 0) >= visible.start
                || !l.rows.is_empty() && below(l, l.rows.len() - 1)
        });
        let end = self.first(lines.len(), |j| past(&lines[j], 0));
        (first..end.max(first)).filter_map(move |j| {
            let l = &lines[j];
            let rows =
                self.first(l.rows.len(), |r| below(l, r))..self.first(l.rows.len(), |r| past(l, r));
            (!rows.is_empty()).then_some((j, rows))
        })
    }

    /// The first of `0..n` where `past` holds, where it holds from some point on, found by halving; each look counts.
    fn first(&self, n: usize, past: impl Fn(usize) -> bool) -> usize {
        let (mut lo, mut hi) = (0, n);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            #[cfg(feature = "probes")]
            self.looked.set(self.looked.get() + 1);
            if past(mid) {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        lo
    }

    /// The rows from the first whose bottom is at or below `y` on, down the page, each with its top and height.
    pub fn rows_from(&self, y: Pixels) -> impl Iterator<Item = (Pixels, Pixels, Row)> + '_ {
        std::iter::successors(self.row_from(y), |&r| self.next_row(r)).map(|r| {
            let (top, h) = self.place_of(r);
            (top, h, r)
        })
    }

    /// The last row of the page.
    pub fn last_row(&self) -> Option<Row> {
        let block = self
            .blocks
            .len()
            .checked_sub(1)
            .and_then(|k| self.last_in(k));
        let gap = self.gaps.len().checked_sub(1).map(Row::Gap);
        self.pick(block, gap, true)
    }

    /// Every row top to bottom (for tests and tools).
    pub fn rows(&self) -> Vec<(Pixels, Pixels, Row)> {
        self.rows_from(Pixels::MIN).collect()
    }
}
