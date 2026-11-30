//! The page's rows in order down the page, found from the blocks and the blank lines where they are, so an edit leaves no list of rows to rebuild.
use super::layout::{Row, TextLayout};
use gpui::Pixels;

impl TextLayout {
    /// Where `row` is down the page, and how tall.
    pub fn place_of(&self, row: Row) -> (Pixels, Pixels) {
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
        let text = self.blocks[k..].iter().enumerate().find_map(|(n, b)| {
            let h = b.style.line_height;
            b.lines.iter().enumerate().find_map(|(line, l)| {
                let row = (0..l.rows.len()).find(|&r| b.top + l.top + h * r as f32 + h >= y)?;
                Some(Row::Text {
                    block: k + n,
                    line,
                    row,
                })
            })
        });
        let g = self.gaps.partition_point(|g| g.top + g.height < y);
        let gap = (g < self.gaps.len()).then_some(Row::Gap(g));
        self.pick(text, gap, false)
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
