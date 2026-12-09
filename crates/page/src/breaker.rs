use super::line::{Line, RowText};
pub use super::measure::{Caches, Tabs};
use super::measure::{Measure, RunCursor, expand_tabs, glyphs, key, shape_text};
use super::segments::{RowIn, levels, row, sizes};
use gpui::{Pixels, TextRun, Window, px};
use std::ops::Range;
use std::sync::Arc;

pub type ChipFace = (Pixels, bool);

pub struct Wrap<'a> {
    pub width: Pixels,
    pub first_indent: Pixels,
    pub indent_wrap: bool,
    pub size: Pixels,
    pub line_height: Pixels,
    pub code: &'a [Range<usize>],
    pub hangs: &'a [Range<usize>],
    pub code_size: Option<Pixels>,
    pub chip: Option<ChipFace>,
    pub reach: Pixels,
    pub hidden: &'a [(usize, Pixels)],
    pub tab: Pixels,
    pub atoms: &'a [Range<usize>],
    pub caches: &'a Caches,
}

impl Wrap<'_> {
    pub(super) fn size_of(&self, r: Option<&TextRun>) -> Pixels {
        let family = r.map(|r| r.font.family.as_ref());
        let label_weight = r.is_some_and(|r| {
            matches!(
                r.font.weight,
                gpui::FontWeight::MEDIUM | gpui::FontWeight::SEMIBOLD
            )
        });
        match (self.code_size, self.chip, family) {
            (Some(c), _, Some(crate::style::MONO)) => c,
            (_, Some((c, only_label)), Some(crate::style::SANS)) if !only_label || label_weight => {
                c
            }
            _ => self.size,
        }
    }
}

struct LineIn<'a> {
    part: &'a str,
    start: usize,
    runs: &'a [TextRun],
    body: usize,
    hidden: Pixels,
    atoms: &'a [Range<usize>],
    code: &'a [Range<usize>],
}

impl LineIn<'_> {
    fn key(&self, wrap: &Wrap) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::DefaultHasher::new();
        let end = self.start + self.part.len() + 1;
        let local = |r: &Range<usize>| {
            let clip = r.start.max(self.start)..r.end.min(end);
            (clip.start - self.start, clip.end - self.start)
        };
        (
            self.body,
            f32::from(self.hidden).to_bits(),
            wrap.indent_wrap,
        )
            .hash(&mut h);
        f32::from(wrap.reach).to_bits().hash(&mut h);
        wrap.code_size.map(|c| f32::from(c).to_bits()).hash(&mut h);
        wrap.chip
            .map(|(s, m)| (f32::from(s).to_bits(), m))
            .hash(&mut h);
        let first_indent = if self.start == 0 {
            wrap.first_indent
        } else {
            px(0.)
        };
        (
            f32::from(wrap.width).to_bits(),
            f32::from(first_indent).to_bits(),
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
    let plain: Vec<TextRun> = (line.runs.iter())
        .map(|r| TextRun {
            underline: None,
            strikethrough: None,
            ..r.clone()
        })
        .collect();
    let measure = Measure::new(drawn, &plain, &opportunities, tab, &|t, r| {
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
    let first_indent = if line.start == 0 {
        wrap.first_indent
    } else {
        px(0.)
    };
    let rest_indent = wrap_indent(drawn, body, &measure, wrap);
    let ends = fit.row_ends(
        &breaks,
        body,
        (wrap.width - first_indent).max(px(40.)),
        (wrap.width - rest_indent).max(px(40.)),
    );
    let mut cursor = RunCursor::new(&plain);
    let mut shape = |r: Range<usize>| {
        let tabs = Tabs {
            origin: tab.origin + measure.at(r.start),
            every: tab.every,
        };
        let runs = cursor.take(r.clone());
        let shaped = shape_cached(&drawn[r], &runs, tabs, wrap, window);
        (shaped, super::line::inks_of(&runs))
    };
    let sizes = sizes(line.runs, wrap);
    let levels = levels(drawn);
    let mut from = 0;
    let mut rows = Vec::new();
    for &end in ends.iter().chain([&part.len()]) {
        let row_in = RowIn {
            range: from..end,
            soft: end < part.len(),
            hang: (body, wrap.reach),
            sizes: &sizes,
            levels: &levels,
            runs: line.runs,
            chip: wrap.chip.map(|(s, _)| s),
            start_x: if from == 0 { first_indent } else { rest_indent },
        };
        rows.push(row(drawn, row_in, &mut shape));
        from = end;
    }
    rows
}

fn wrap_indent(drawn: &str, body: usize, measure: &Measure, wrap: &Wrap) -> Pixels {
    if !wrap.indent_wrap {
        return px(0.);
    }
    let lead = drawn[body..]
        .bytes()
        .take_while(|&b| b == b' ' || b == b'\t')
        .count();
    if lead == 0 || body + lead >= drawn.len() {
        return px(0.);
    }
    let cap = (wrap.width - px(40.)).max(px(0.)).min(wrap.width / 2.);
    measure.width(body, body + lead).min(cap)
}

fn shape_cached(
    text: &str,
    runs: &[TextRun],
    tabs: Tabs,
    wrap: &Wrap,
    window: &Window,
) -> gpui::ShapedLine {
    let size = wrap.size_of(runs.first());
    wrap.caches.shapes.get(row_key(text, runs, size, tabs), || {
        let mut s = shape_text(text, runs, size, window);
        if text.contains('\t') {
            expand_tabs(&mut s, tabs);
        }
        s
    })
}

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

struct Fit<'a> {
    text: &'a str,
    measure: &'a Measure,
    atoms: &'a [Range<usize>],
}

impl Fit<'_> {
    fn inside(&self, b: usize) -> bool {
        let k = self.atoms.partition_point(|a| a.end <= b);
        self.atoms.get(k).is_some_and(|a| a.start < b)
    }

    fn trimmed(&self, from: usize, b: usize) -> usize {
        from + self.text[from..b].trim_end().len()
    }

    fn row_ends(
        &self,
        breaks: &[usize],
        body: usize,
        first_width: Pixels,
        rest_width: Pixels,
    ) -> Vec<usize> {
        let len = self.text.len();
        let mut breaks: Vec<usize> = (breaks.iter().copied())
            .filter(|&b| b > body && self.measure.is_boundary(b) && !self.inside(b))
            .collect();
        // UAX #14 merges a widget's leading space with a space before it, putting the break inside the widget.
        for a in self.atoms {
            if a.start > body
                && self.measure.is_boundary(a.start)
                && !self.inside(a.start)
                && self.text[..a.start].ends_with(char::is_whitespace)
            {
                breaks.push(a.start);
            }
        }
        breaks.sort_unstable();
        breaks.dedup();
        let (mut ends, mut from, mut next) = (Vec::new(), body, 0);
        loop {
            let avail = if ends.is_empty() {
                first_width
            } else {
                rest_width
            };
            if self.measure.width(from, self.trimmed(from, len)) <= avail {
                break;
            }
            while breaks.get(next).is_some_and(|&b| b <= from) {
                next += 1;
            }
            let mut best = None;
            while let Some(&b) = breaks.get(next) {
                let trim = self.trimmed(from, b);
                if self.measure.width(from, trim) > avail {
                    break;
                }
                if trim > from {
                    best = Some(b);
                }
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
