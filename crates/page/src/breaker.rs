//! Breaking lines into rows: graphemes measured in reading order, rows ending where Unicode allows a break and never inside a grapheme or a widget; each row is painted and measured from the same shaped segments.
use super::line::{Line, RowText};
pub use super::measure::{Caches, Tabs};
use super::measure::{Measure, RunCursor, expand_tabs, glyphs, key, shape_text};
use super::segments::{RowIn, row, sizes};
use gpui::{Pixels, TextRun, Window, px};
use std::ops::Range;
use std::sync::Arc;

/// How a block's text is broken into rows.
pub struct Wrap<'a> {
    pub width: Pixels,
    pub size: Pixels,
    pub line_height: Pixels,
    /// Shown ranges set in code, which breaks only after a space, in order.
    pub code: &'a [Range<usize>],
    /// Shown ranges that hang left of the text after them, in order.
    pub hangs: &'a [Range<usize>],
    /// The size of code in text of another face, and the ascent and descent of the text's face, whose baseline code sits on.
    pub code_size: Option<CodeSize>,
    /// How far left of the text a hung prefix starts at least: a setting's key starts at the key column's left edge, and one wider than the column ends at the value.
    pub reach: Pixels,
    /// Where a line starts after hidden indentation, and how wide it is, in order.
    pub hidden: &'a [(usize, Pixels)],
    /// How far apart tab stops are.
    pub tab: Pixels,
    /// Shown ranges no row breaks inside, in order: widgets.
    pub atoms: &'a [Range<usize>],
    /// Measured pieces and shaped rows kept between layouts.
    pub caches: &'a Caches,
}

/// Code set among text of another face: its size, and the text's ascent and descent at the block's size.
#[derive(Clone, Copy)]
pub struct CodeSize {
    pub size: Pixels,
    pub ascent: Pixels,
    pub descent: Pixels,
}

impl Wrap<'_> {
    /// The size run `r` is set at: code among text of another face at the code size, and everything else at the block's.
    pub(super) fn size_of(&self, r: Option<&TextRun>) -> Pixels {
        match (self.code_size, r) {
            (Some(c), Some(r)) if r.font.family.as_ref() == crate::style::MONO => c.size,
            _ => self.size,
        }
    }

    /// How far down a segment shaped at `shaped`'s size sits, so its baseline meets the text's: none for the text's own size.
    fn drop_of(&self, shaped: &gpui::ShapedLine) -> Pixels {
        match self.code_size {
            Some(c) if shaped.font_size != self.size => {
                (c.ascent - c.descent - shaped.ascent + shaped.descent) / 2.
            }
            _ => px(0.),
        }
    }
}

/// One line of the text as `line_rows` takes it.
struct LineIn<'a> {
    part: &'a str,
    start: usize,
    runs: &'a [TextRun],
    /// Where the hung prefix ends, in the line.
    body: usize,
    hidden: Pixels,
    /// The widgets that reach into the line, in shown offsets.
    atoms: &'a [Range<usize>],
    /// The code that reaches into the line, in shown offsets.
    code: &'a [Range<usize>],
}

impl LineIn<'_> {
    /// A key for everything the line's rows depend on.
    fn key(&self, wrap: &Wrap) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::DefaultHasher::new();
        let end = self.start + self.part.len() + 1;
        let local = |r: &Range<usize>| {
            let clip = r.start.max(self.start)..r.end.min(end);
            (clip.start - self.start, clip.end - self.start)
        };
        (self.body, f32::from(self.hidden).to_bits()).hash(&mut h);
        f32::from(wrap.reach).to_bits().hash(&mut h);
        (wrap
            .code_size
            .map(|c| [c.size, c.ascent, c.descent].map(|p| f32::from(p).to_bits())))
        .hash(&mut h);
        (
            f32::from(wrap.width).to_bits(),
            f32::from(wrap.tab).to_bits(),
        )
            .hash(&mut h);
        self.atoms.iter().map(local).for_each(|r| r.hash(&mut h));
        u8::MAX.hash(&mut h);
        self.code.iter().map(local).for_each(|r| r.hash(&mut h));
        let k = h.finish();
        key(self.part, self.runs, wrap.size, (k ^ (k >> 32)) as u32)
    }
}

/// Ranges in `all`, sorted by start, that end after `from` and start before `end`; `next` moves past those ending at or before `from`.
fn overlapping<'a>(
    all: &'a [Range<usize>],
    next: &mut usize,
    from: usize,
    end: usize,
) -> &'a [Range<usize>] {
    while all.get(*next).is_some_and(|r| r.end <= from) {
        *next += 1;
    }
    let last = *next + all[*next..].partition_point(|r| r.start < end);
    &all[*next..last]
}

/// `text` shaped with `runs` into lines and rows; their total height.
pub fn shape(text: &str, runs: &[TextRun], wrap: &Wrap, window: &Window) -> (Vec<Line>, Pixels) {
    let mut lines = Vec::new();
    let mut runs = RunCursor::new(runs);
    let (mut top, mut start) = (px(0.), 0);
    let (mut hang, mut hidden, mut atom, mut code) = (0, 0, 0, 0);
    for part in text.split('\n') {
        let end = start + part.len();
        while wrap.hangs.get(hang).is_some_and(|h| h.start < start) {
            hang += 1;
        }
        let mut body = start;
        while let Some(h) = wrap.hangs.get(hang).filter(|h| h.start == body) {
            (body, hang) = (h.end, hang + 1);
        }
        while wrap.hidden.get(hidden).is_some_and(|h| h.0 < start) {
            hidden += 1;
        }
        let line_runs = runs.take(start..end);
        let line = LineIn {
            part,
            start,
            runs: &line_runs,
            body: body - start,
            hidden: wrap
                .hidden
                .get(hidden)
                .filter(|h| h.0 == start)
                .map_or(px(0.), |h| h.1),
            atoms: overlapping(wrap.atoms, &mut atom, start, end),
            code: overlapping(wrap.code, &mut code, start, end + 1),
        };
        let key = line.key(wrap);
        let rows = (wrap.caches.lines).get(key, || Arc::new(line_rows(&line, wrap, window)));
        let height = wrap.line_height * rows.len() as f32;
        lines.push(Line {
            start,
            len: part.len(),
            top,
            rows,
            key,
        });
        top += height;
        start = end + 1;
    }
    (lines, top)
}

/// The rows of one line.
fn line_rows(line: &LineIn, wrap: &Wrap, window: &Window) -> Vec<RowText> {
    let part = line.part;
    let drawn = part.strip_suffix('\r').unwrap_or(part);
    let tab = Tabs {
        origin: line.hidden,
        every: wrap.tab,
    };
    let opportunities: Vec<usize> = unicode_linebreak::linebreaks(drawn)
        .map(|(i, _)| i)
        .collect();
    let measure = Measure::new(drawn, line.runs, &opportunities, tab, &|t, r| {
        let size = wrap.size_of(r.first());
        let k = key(t, r, size, 0);
        wrap.caches
            .widths
            .get(k, || Arc::new(glyphs(&shape_text(t, r, size, window))))
    });
    let body = line.body.min(drawn.len());
    let atoms: Vec<Range<usize>> = (line.atoms.iter())
        .map(|a| a.start.saturating_sub(line.start)..(a.end - line.start).min(drawn.len()))
        .collect();
    let fit = Fit {
        text: drawn,
        measure: &measure,
        atoms: &atoms,
    };
    let in_code = |d: usize| super::runs::code_at(line.code, d);
    let breaks = breaks(drawn, &opportunities, line.start, &in_code);
    let ends = fit.row_ends(&breaks, body, wrap.width);
    let mut cursor = RunCursor::new(line.runs);
    let mut shape = |r: Range<usize>| {
        let origin = tab.origin + measure.at(r.start);
        let runs = cursor.take(r.clone());
        let text = &drawn[r];
        let tabs = Tabs {
            origin,
            every: tab.every,
        };
        let size = wrap.size_of(runs.first());
        let shaped = wrap
            .caches
            .shapes
            .get(row_key(text, &runs, size, tabs), || {
                let mut s = shape_text(text, &runs, size, window);
                if text.contains('\t') {
                    expand_tabs(&mut s, tabs);
                }
                s
            });
        let drop = wrap.drop_of(&shaped);
        (shaped, drop)
    };
    let sizes = sizes(line.runs, wrap);
    let mut from = 0;
    let mut rows = Vec::new();
    for &end in ends.iter().chain([&part.len()]) {
        let hang = (body, wrap.reach);
        let row_in = RowIn {
            range: from..end,
            soft: end < part.len(),
            hang,
            sizes: &sizes,
        };
        rows.push(row(drawn, row_in, &mut shape));
        from = end;
    }
    rows
}

/// What a row's shape is kept under: its text and style, and its tab stops when it holds a tab.
fn row_key(text: &str, runs: &[TextRun], size: Pixels, tabs: Tabs) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    if text.contains('\t') {
        (
            f32::from(tabs.origin).to_bits(),
            f32::from(tabs.every).to_bits(),
        )
            .hash(&mut h);
    }
    let stops = h.finish();
    key(text, runs, size, (stops ^ (stops >> 32)) as u32)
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
            .filter(|&b| b > body && self.measure.is_boundary(b) && !self.inside(b))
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

#[cfg(test)]
mod tests {
    use super::{Tabs, breaks, row_key};
    use gpui::px;

    #[test]
    fn a_row_with_a_tab_is_kept_by_its_tab_stops() {
        let tabs = |origin: f32, every: f32| Tabs {
            origin: px(origin),
            every: px(every),
        };
        let size = px(16.);
        let k = |t: &str, s: Tabs| row_key(t, &[], size, s);
        assert_ne!(k("a\tb", tabs(0., 64.)), k("a\tb", tabs(0., 72.)));
        assert_ne!(k("a\tb", tabs(0., 64.)), k("a\tb", tabs(3., 64.)));
        assert_eq!(k("a b", tabs(0., 64.)), k("a b", tabs(9., 72.)));
    }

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
