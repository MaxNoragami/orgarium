//! Breaking lines into rows: graphemes measured in reading order, rows ending where Unicode allows a break and never inside a widget, each row shaped on its own.
use super::line::{Cluster, Line, RowText};
use super::measure::{Measure, RunCursor, expand_tabs, glyphs, shape_text};
pub use super::measure::{Tabs, Widths};
use gpui::{Pixels, ShapedLine, TextRun, Window, px};
use std::ops::Range;
use unicode_bidi::{BidiInfo, Level};
use unicode_segmentation::UnicodeSegmentation;

/// How a block's text is broken into rows.
pub struct Wrap<'a> {
    pub width: Pixels,
    pub size: Pixels,
    pub line_height: Pixels,
    /// Whether the character ending at a shown offset is code, which breaks only after a space.
    pub code: &'a dyn Fn(usize) -> bool,
    /// How many bytes from a line's start hang left of the text column.
    pub hang: &'a dyn Fn(usize) -> usize,
    /// How wide the indentation hidden before a line's start is.
    pub hidden: &'a dyn Fn(usize) -> Pixels,
    /// How far apart tab stops are.
    pub tab: Pixels,
    /// Shown ranges no row breaks inside, in order: widgets.
    pub atoms: &'a [Range<usize>],
    /// Glyphs measured before, kept while layouts use them.
    pub widths: &'a Widths,
}

/// `text` shaped with `runs` into lines and rows; their total height.
pub fn shape(text: &str, runs: &[TextRun], wrap: &Wrap, window: &Window) -> (Vec<Line>, Pixels) {
    let mut lines = Vec::new();
    let mut runs = RunCursor::new(runs);
    let mut top = px(0.);
    let mut start = 0;
    for part in text.split('\n') {
        let end = start + part.len();
        let line_runs = runs.take(start..end);
        let rows = line_rows(part, start, &line_runs, wrap, window);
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

/// The rows of the line `part`, which starts at shown offset `start`.
fn line_rows(
    part: &str,
    start: usize,
    runs: &[TextRun],
    wrap: &Wrap,
    window: &Window,
) -> Vec<RowText> {
    let drawn = part.strip_suffix('\r').unwrap_or(part);
    let tab = Tabs {
        origin: (wrap.hidden)(start),
        every: wrap.tab,
    };
    let opportunities: Vec<usize> = unicode_linebreak::linebreaks(drawn)
        .map(|(i, _)| i)
        .collect();
    let measure = Measure::new(drawn, runs, &opportunities, tab, &|t, r| {
        wrap.widths.get(t, r, wrap.size, || {
            glyphs(&shape_text(t, r, wrap.size, window))
        })
    });
    let body = (wrap.hang)(start).min(drawn.len());
    let hang = measure.width(0, body);
    let atoms: Vec<Range<usize>> = (wrap.atoms.iter())
        .filter(|a| a.start < start + drawn.len() && a.end > start)
        .map(|a| a.start.saturating_sub(start)..(a.end - start).min(drawn.len()))
        .collect();
    let fit = Fit {
        text: drawn,
        measure: &measure,
        atoms: &atoms,
    };
    let breaks = breaks(drawn, &opportunities, start, wrap.code);
    let ends = fit.row_ends(&breaks, body, wrap.width);
    let levels = levels(drawn);
    let mut cursor = RunCursor::new(runs);
    let mut from = 0;
    let mut rows = Vec::new();
    for (n, &end) in ends.iter().chain([&part.len()]).enumerate() {
        let r = from..end.min(drawn.len());
        let tabs = Tabs {
            origin: tab.origin + measure.at(r.start),
            every: tab.every,
        };
        let mut row = RowText {
            range: from..end,
            x: if n == 0 { -hang } else { px(0.) },
            runs: cursor.take(r.clone()),
            tabs,
            clusters: Vec::new(),
        };
        let soft = end < part.len();
        row.clusters = if levels[r.clone()].iter().any(|l| l.is_rtl()) {
            let ink = if soft {
                drawn[r.clone()].trim_end()
            } else {
                &drawn[r.clone()]
            };
            let shaped = row.shape(ink, wrap.size, window);
            shaped_clusters(drawn, r, &shaped, &levels, soft)
        } else {
            measure.clusters(drawn, r, soft)
        };
        rows.push(row);
        from = end;
    }
    rows
}

impl RowText {
    /// The row shaped for drawing: `text` is its own, less the spaces it ends with at a soft wrap; tabs at their stops.
    pub fn shape(&self, text: &str, size: Pixels, window: &Window) -> ShapedLine {
        let runs = RunCursor::new(&self.runs).take(0..text.len());
        let mut shaped = shape_text(text, &runs, size, window);
        if text.contains('\t') {
            expand_tabs(&mut shaped, self.tabs);
        }
        shaped
    }
}

/// A line's text, how wide it is, and the widgets in it: where its rows may end.
struct Fit<'a> {
    text: &'a str,
    measure: &'a Measure,
    atoms: &'a [Range<usize>],
}

impl Fit<'_> {
    /// Whether a row may not end at `b`, inside a widget.
    fn inside(&self, b: usize) -> bool {
        let k = self.atoms.partition_point(|a| a.end <= b);
        self.atoms.get(k).is_some_and(|a| a.start < b)
    }

    /// `b` less the spaces before it, down to `from`.
    fn trimmed(&self, from: usize, b: usize) -> usize {
        from + self.text[from..b].trim_end().len()
    }

    /// Where each row but the last ends: the first measured from `body`, the hung prefix before it not counted.
    fn row_ends(&self, breaks: &[usize], body: usize, width: Pixels) -> Vec<usize> {
        let len = self.text.len();
        let breaks: Vec<usize> = (breaks.iter().copied())
            .filter(|&b| b > body && !self.inside(b))
            .collect();
        let (mut ends, mut from, avail, mut next) = (Vec::new(), body, width, 0);
        while self.measure.width(from, self.trimmed(from, len)) > avail {
            while breaks.get(next).is_some_and(|&b| b <= from) {
                next += 1;
            }
            let mut best = None;
            while let Some(&b) = breaks.get(next) {
                if self.measure.width(from, self.trimmed(from, b)) > avail {
                    break;
                }
                best = Some(b);
                next += 1;
            }
            let end = best.unwrap_or_else(|| self.forced(from, avail));
            if end >= len {
                break;
            }
            ends.push(end);
            from = end;
        }
        ends
    }

    /// For a word longer than a row: the last grapheme boundary that fits outside a widget, and at least one grapheme.
    fn forced(&self, from: usize, avail: Pixels) -> usize {
        let m = self.measure;
        let mut k = m.boundary(from) + 1;
        let mut last = None;
        while let Some(&b) = m.starts.get(k) {
            if !self.inside(b) {
                if m.width(from, b) > avail {
                    return last.unwrap_or(b);
                }
                last = Some(b);
            }
            k += 1;
        }
        self.text.len()
    }
}

/// Where a row may start in `line`, which begins at shown offset `at`: Unicode's line-break opportunities, in code only after a space.
pub(super) fn breaks(
    line: &str,
    opportunities: &[usize],
    at: usize,
    code: &dyn Fn(usize) -> bool,
) -> Vec<usize> {
    (opportunities.iter().copied())
        .filter(|&i| i < line.len())
        .filter(|&i| !code(at + i) || line[..i].ends_with(char::is_whitespace))
        .collect()
}

/// The bidi embedding level of each byte of `text`.
fn levels(text: &str) -> Vec<Level> {
    let ltr = || vec![Level::ltr(); text.len()];
    if text.is_ascii() {
        return ltr();
    }
    let info = BidiInfo::new(text, None);
    if info.has_rtl() { info.levels } else { ltr() }
}

/// The graphemes of row `r` of `text`, from the row's own shaping, in reading order; at a soft wrap the spaces it ends with take no width.
fn shaped_clusters(
    text: &str,
    r: Range<usize>,
    shaped: &ShapedLine,
    levels: &[Level],
    soft: bool,
) -> Vec<Cluster> {
    let t = &text[r.clone()];
    let mut out: Vec<Cluster> = (t.grapheme_indices(true))
        .map(|(i, g)| Cluster {
            range: r.start + i..r.start + i + g.len(),
            x: px(f32::MAX),
            w: px(0.),
            rtl: levels.get(r.start + i).is_some_and(|l| l.is_rtl()),
        })
        .collect();
    for (index, x, w) in glyphs(shaped) {
        let k = out
            .partition_point(|c| c.range.start <= r.start + index)
            .saturating_sub(1);
        if let Some(c) = out.get_mut(k) {
            c.x = c.x.min(x);
            c.w += w;
        }
    }
    let ink = r.start + t.trim_end().len();
    let mut pen = px(0.);
    for c in &mut out {
        if c.x == px(f32::MAX) || (soft && c.range.start >= ink) {
            (c.x, c.w) = (pen, px(0.));
        }
        pen = if c.rtl { c.x } else { c.x + c.w };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::breaks;

    fn at_breaks(line: &str, code: bool) -> Vec<usize> {
        let all: Vec<usize> = unicode_linebreak::linebreaks(line)
            .map(|(i, _)| i)
            .collect();
        breaks(line, &all, 0, &|_| code)
    }

    #[test]
    fn rows_may_start_after_spaces_and_in_prose_after_a_slash() {
        assert_eq!(at_breaks("one two", false), [4]);
        assert_eq!(at_breaks("path/to x", false), [5, 8]);
        assert_eq!(at_breaks("#+filetags", false), Vec::<usize>::new());
        assert_eq!(
            at_breaks("path/to x", true),
            [8],
            "code breaks after a space"
        );
    }
}
