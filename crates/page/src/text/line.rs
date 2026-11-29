//! A line of what a block shows, broken into rows where Unicode allows a
//! line break, each row shaped on its own with its own range of text.
use gpui::{LineLayout, Pixels, ShapedLine, SharedString, TextRun, Window, px};
use std::ops::Range;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

/// A drawn row of a line: its range and its shaped text.
pub struct RowText {
    /// Offsets in the line; the end is the next row's start.
    pub range: Range<usize>,
    /// Left edge, from the block's text column.
    pub x: Pixels,
    pub shaped: ShapedLine,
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
    /// The row that shows line offset `i`. Where one row ends and the
    /// next starts, `end` takes the upper row.
    pub fn row_of(&self, i: usize, end: bool) -> usize {
        let last = self.rows.len() - 1;
        let n = self
            .rows
            .iter()
            .position(|r| i < r.range.end)
            .map_or(last, |n| n.min(last));
        if end && n > 0 && self.rows[n].range.start == i {
            n - 1
        } else {
            n
        }
    }

    /// Where line offset `i` is drawn in row `r`, from the text column.
    pub fn x(&self, r: usize, i: usize) -> Pixels {
        let row = &self.rows[r];
        let i = i.clamp(row.range.start, row.range.end);
        row.x + row.shaped.x_for_index(i - row.range.start)
    }

    /// The line offset in row `r` nearest to `x`.
    pub fn closest(&self, r: usize, x: Pixels) -> usize {
        let row = &self.rows[r];
        row.range.start + row.shaped.closest_index_for_x(x - row.x)
    }

    /// The line offset of the character under `x` in row `r`, if any.
    pub fn index_at(&self, r: usize, x: Pixels) -> Option<usize> {
        let row = &self.rows[r];
        let x = x - row.x;
        (x >= px(0.)).then_some(())?;
        Some(row.range.start + row.shaped.index_for_x(x)?)
    }

    /// Whether row `r` ends at a soft wrap, not with the line.
    pub fn wraps_after(&self, r: usize) -> bool {
        r + 1 < self.rows.len()
    }
}

/// How a block's text is broken into rows.
pub struct Wrap<'a> {
    pub width: Pixels,
    pub size: Pixels,
    pub line_height: Pixels,
    /// Whether the character ending at a shown offset is code, which
    /// breaks only after a space.
    pub code: &'a dyn Fn(usize) -> bool,
    /// How many bytes from a line's start hang left of the text column.
    pub hang: &'a dyn Fn(usize) -> usize,
    /// How wide the indentation hidden before a line's start is.
    pub hidden: &'a dyn Fn(usize) -> Pixels,
    /// How far apart tab stops are.
    pub tab: Pixels,
}

/// `text` shaped with `runs` into lines and rows; their total height.
pub fn shape(text: &str, runs: &[TextRun], wrap: &Wrap, window: &Window) -> (Vec<Line>, Pixels) {
    let mut lines = Vec::new();
    let mut top = px(0.);
    let mut start = 0;
    for part in text.split('\n') {
        let end = start + part.len();
        let mut shaped = window.text_system().shape_line(
            SharedString::from(part.to_owned()),
            wrap.size,
            &runs_in(runs, start..end),
            None,
        );
        if part.contains('\t') {
            expand_tabs(&mut shaped, (wrap.hidden)(start), wrap.tab);
        }
        let hang = match (wrap.hang)(start).min(part.len()) {
            0 => px(0.),
            n => shaped.x_for_index(n),
        };
        let breaks = breaks(part, start, wrap.code);
        let ends = row_ends(&shaped, &breaks, wrap.width, hang);
        let mut rows = split(shaped, &ends);
        rows[0].x = -hang;
        let height = wrap.line_height * rows.len() as f32;
        lines.push(Line {
            start,
            len: part.len(),
            top,
            rows,
        });
        top += height;
        start = end + 1;
    }
    (lines, top)
}

/// The runs over `range` of the text, cut to it.
fn runs_in(runs: &[TextRun], range: Range<usize>) -> Vec<TextRun> {
    let mut out = Vec::new();
    let mut at = 0;
    for run in runs {
        let (a, b) = (at.max(range.start), (at + run.len).min(range.end));
        if a < b {
            out.push(TextRun {
                len: b - a,
                ..run.clone()
            });
        }
        at += run.len;
    }
    out
}

/// Where a row may start in `line`, which begins at shown offset `at`:
/// Unicode's line-break opportunities, in code only after a space.
fn breaks(line: &str, at: usize, code: &dyn Fn(usize) -> bool) -> Vec<usize> {
    unicode_linebreak::linebreaks(line)
        .map(|(i, _)| i)
        .filter(|&i| i < line.len())
        .filter(|&i| !code(at + i) || line[..i].ends_with(char::is_whitespace))
        .collect()
}

/// Where each row but the last ends: the last break whose text, less its
/// trailing spaces, fits; or, for a word longer than a row, the last
/// grapheme that fits, and at least one.
fn row_ends(line: &ShapedLine, breaks: &[usize], width: Pixels, hang: Pixels) -> Vec<usize> {
    let layout: &LineLayout = line;
    let text = line.text.as_ref();
    let mut ends = Vec::new();
    let mut start = 0;
    loop {
        let width = if ends.is_empty() { width + hang } else { width };
        let x0 = layout.x_for_index(start);
        if layout.width - x0 <= width {
            return ends;
        }
        let fits = |b: usize| {
            let trimmed = start + text[start..b].trim_end().len();
            layout.x_for_index(trimmed) - x0 <= width
        };
        let at_break = breaks
            .iter()
            .copied()
            .filter(|&b| b > start)
            .take_while(|&b| fits(b))
            .last();
        let end = at_break.unwrap_or_else(|| {
            let mut graphemes = text[start..]
                .grapheme_indices(true)
                .map(|(i, g)| start + i + g.len());
            let first = graphemes.next().unwrap_or(text.len());
            graphemes.take_while(|&g| fits(g)).last().unwrap_or(first)
        });
        if end >= text.len() {
            return ends;
        }
        ends.push(end);
        start = end;
    }
}

/// Tabs in `line` advance to the next stop, `tab` apart from the line's
/// start in the source, `hidden` before what is shown.
fn expand_tabs(line: &mut ShapedLine, hidden: Pixels, tab: Pixels) {
    let layout: &LineLayout = line;
    let text = line.text.clone();
    let mut runs = layout.runs.clone();
    let order: Vec<(usize, usize)> = (runs.iter().enumerate())
        .flat_map(|(r, run)| (0..run.glyphs.len()).map(move |g| (r, g)))
        .collect();
    let mut shift = px(0.);
    for (k, &(r, g)) in order.iter().enumerate() {
        let glyph = &layout.runs[r].glyphs[g];
        let x = glyph.position.x + shift;
        runs[r].glyphs[g].position.x = x;
        if text[glyph.index..].starts_with('\t') {
            let next = order
                .get(k + 1)
                .map_or(layout.width, |&(r, g)| layout.runs[r].glyphs[g].position.x);
            let stop = tab * (((hidden + x) / tab).floor() + 1.) - hidden;
            shift = stop - next;
        }
    }
    let expanded = LineLayout {
        font_size: layout.font_size,
        width: layout.width + shift,
        ascent: layout.ascent,
        descent: layout.descent,
        runs,
        len: layout.len,
    };
    let target: &mut Arc<LineLayout> = line;
    *target = Arc::new(expanded);
}

/// `line` cut at `ends` into rows.
fn split(line: ShapedLine, ends: &[usize]) -> Vec<RowText> {
    let len = line.len();
    let mut cursor = line.cursor();
    let mut start = 0;
    let mut rows = Vec::new();
    for &end in ends.iter().chain([&len]) {
        rows.push(RowText {
            range: start..end,
            x: px(0.),
            shaped: cursor.take_until(end),
        });
        start = end;
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::breaks;

    #[test]
    fn rows_may_start_after_spaces_and_in_prose_after_a_slash() {
        let prose = |_| false;
        assert_eq!(breaks("one two", 0, &prose), [4]);
        assert_eq!(breaks("path/to x", 0, &prose), [5, 8]);
        assert_eq!(breaks("#+filetags", 0, &prose), Vec::<usize>::new());
        let code = |_| true;
        assert_eq!(
            breaks("path/to x", 0, &code),
            [8],
            "code breaks after a space"
        );
    }
}
