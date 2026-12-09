use gpui::{Hsla, LineLayout, Pixels, ShapedLine, SharedString, TextRun, Window, px};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

pub type Glyphs = Arc<Vec<Glyph>>;

pub struct Kept<T> {
    now: RefCell<HashMap<u64, T>>,
    last: RefCell<HashMap<u64, T>>,
}

impl<T> Default for Kept<T> {
    fn default() -> Self {
        Self {
            now: RefCell::default(),
            last: RefCell::default(),
        }
    }
}

impl<T: Clone> Kept<T> {
    pub fn next_round(&self) {
        let now = std::mem::take(&mut *self.now.borrow_mut());
        *self.last.borrow_mut() = now;
    }

    pub fn offer(&self, key: u64, value: T) {
        if !self.now.borrow().contains_key(&key) {
            self.last.borrow_mut().entry(key).or_insert(value);
        }
    }

    pub(super) fn get(&self, key: u64, make: impl FnOnce() -> T) -> T {
        if let Some(v) = self.now.borrow().get(&key) {
            return v.clone();
        }
        let found = self.last.borrow_mut().remove(&key);
        let v = found.unwrap_or_else(make);
        self.now.borrow_mut().insert(key, v.clone());
        v
    }
}

#[derive(Default)]
pub struct Caches {
    pub widths: Kept<Glyphs>,
    pub shapes: Kept<ShapedLine>,
    pub lines: Kept<Arc<Vec<super::line::RowText>>>,
}

impl Caches {
    pub fn next_round(&self) {
        self.widths.next_round();
        self.shapes.next_round();
        self.lines.next_round();
    }
}

pub(super) fn key(text: &str, runs: &[TextRun], size: Pixels, extra: u32) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    (text, f32::from(size).to_bits(), extra).hash(&mut h);
    let color = |c: Hsla| [c.h, c.s, c.l, c.a].map(f32::to_bits);
    for r in runs {
        (r.len, &r.font, color(r.color)).hash(&mut h);
        r.background_color.map(color).hash(&mut h);
        let u = r
            .underline
            .map(|u| (f32::from(u.thickness).to_bits(), u.color.map(color), u.wavy));
        u.hash(&mut h);
        let s = r
            .strikethrough
            .map(|s| (f32::from(s.thickness).to_bits(), s.color.map(color)));
        s.hash(&mut h);
    }
    h.finish()
}

pub(super) fn shape_text(
    text: &str,
    runs: &[TextRun],
    size: Pixels,
    window: &Window,
) -> ShapedLine {
    let text = SharedString::from(text.to_owned());
    window.text_system().shape_line(text, size, runs, None)
}

pub(super) struct Measure {
    pub(super) starts: Vec<usize>,
    pub(super) before: Vec<Pixels>,
}

impl Measure {
    pub(super) fn new(
        text: &str,
        runs: &[TextRun],
        opportunities: &[usize],
        tabs: Tabs,
        glyphs_of: &dyn Fn(&str, &[TextRun]) -> Glyphs,
    ) -> Self {
        let ascii = text.is_ascii();
        let mut starts: Vec<usize> = if ascii {
            (0..text.len()).collect()
        } else {
            text.grapheme_indices(true).map(|(i, _)| i).collect()
        };
        let mut widths = vec![px(0.); starts.len()];
        let run_ends = runs.iter().scan(0, |at, r| {
            *at += r.len;
            Some(*at)
        });
        let chunks = opportunities
            .iter()
            .copied()
            .filter(|&o| chunk_ends(text, o));
        let mut cuts: Vec<usize> = chunks.chain(run_ends).collect();
        cuts.push(text.len());
        cuts.sort_unstable();
        cuts.dedup();
        let (mut cursor, mut from) = (RunCursor::new(runs), 0);
        for &to in cuts.iter().filter(|&&c| c > 0 && c <= text.len()) {
            let glyphs = glyphs_of(&text[from..to], &cursor.take(from..to));
            for &(index, _, w) in glyphs.iter() {
                let k = if ascii {
                    from + index
                } else {
                    starts
                        .partition_point(|&s| s <= from + index)
                        .saturating_sub(1)
                };
                if let Some(slot) = widths.get_mut(k) {
                    *slot += w;
                }
            }
            from = to;
        }
        starts.push(text.len());
        let mut before = Vec::with_capacity(starts.len());
        let mut sum = px(0.);
        before.push(sum);
        for (k, w) in widths.into_iter().enumerate() {
            sum += if text.as_bytes()[starts[k]] == b'\t' {
                tabs.advance(sum)
            } else {
                w
            };
            before.push(sum);
        }
        Self { starts, before }
    }

    pub(super) fn is_boundary(&self, i: usize) -> bool {
        self.starts.binary_search(&i).is_ok()
    }

    pub(super) fn boundary(&self, i: usize) -> usize {
        self.starts.partition_point(|&s| s < i)
    }

    pub(super) fn at(&self, i: usize) -> Pixels {
        self.before[self.boundary(i)]
    }

    pub(super) fn width(&self, a: usize, b: usize) -> Pixels {
        self.at(b) - self.at(a)
    }
}

pub(super) fn chunk_ends(text: &str, o: usize) -> bool {
    let tail = &text.as_bytes()[o.saturating_sub(6)..o];
    let hash = tail
        .iter()
        .fold(0u32, |h, &b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
    hash % 8 == 0
}

#[derive(Clone, Copy, Debug)]
pub struct Tabs {
    pub origin: Pixels,
    pub every: Pixels,
}

impl Tabs {
    fn advance(&self, x: Pixels) -> Pixels {
        let at = self.origin + x;
        self.every * ((at / self.every).floor() + 1.) - at
    }
}

pub type Glyph = (usize, Pixels, Pixels);

pub(super) fn glyphs(shaped: &ShapedLine) -> Vec<Glyph> {
    let layout: &LineLayout = shaped;
    let mut out: Vec<(usize, Pixels, Pixels)> = (layout.runs.iter())
        .flat_map(|r| r.glyphs.iter().map(|g| (g.index, g.position.x, px(0.))))
        .collect();
    let mut order: Vec<usize> = (0..out.len()).collect();
    if !out.is_sorted_by(|a, b| a.1 <= b.1) {
        order.sort_by(|&a, &b| cmp(out[a].1, out[b].1));
    }
    for n in 0..order.len() {
        let next = order.get(n + 1).map_or(layout.width, |&k| out[k].1);
        let g = &mut out[order[n]];
        g.2 = (next - g.1).max(px(0.));
    }
    out
}

pub(super) fn cmp(a: Pixels, b: Pixels) -> std::cmp::Ordering {
    a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal)
}

/// A tab is a glyph on Linux and macOS, and none on Windows (DirectWrite).
pub(super) fn expand_tabs(line: &mut ShapedLine, tabs: Tabs) {
    let layout: &LineLayout = line;
    let text = line.text.clone();
    let mut runs = layout.runs.clone();
    let order: Vec<(usize, usize)> = (runs.iter().enumerate())
        .flat_map(|(r, run)| (0..run.glyphs.len()).map(move |g| (r, g)))
        .collect();
    let mut pending = text.match_indices('\t').map(|(i, _)| i).peekable();
    let mut shift = px(0.);
    for (k, &(r, g)) in order.iter().enumerate() {
        let glyph = &layout.runs[r].glyphs[g];
        // A tab with no glyph sits, zero wide, where the next glyph starts.
        while pending.next_if(|&t| t < glyph.index).is_some() {
            shift += tabs.advance(glyph.position.x + shift);
        }
        let x = glyph.position.x + shift;
        runs[r].glyphs[g].position.x = x;
        if pending.next_if_eq(&glyph.index).is_some() {
            let next = order
                .get(k + 1)
                .map_or(layout.width, |&(r, g)| layout.runs[r].glyphs[g].position.x);
            shift = x + tabs.advance(x) - next;
        }
    }
    for _ in pending {
        shift += tabs.advance(layout.width + shift);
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

pub(super) struct RunCursor<'a> {
    runs: &'a [TextRun],
    next: usize,
    at: usize,
}

impl<'a> RunCursor<'a> {
    pub(super) fn new(runs: &'a [TextRun]) -> Self {
        Self {
            runs,
            next: 0,
            at: 0,
        }
    }

    pub(super) fn take(&mut self, range: Range<usize>) -> Vec<TextRun> {
        while let Some(run) = self
            .runs
            .get(self.next)
            .filter(|r| self.at + r.len <= range.start)
        {
            self.at += run.len;
            self.next += 1;
        }
        let mut out = Vec::new();
        let mut at = self.at;
        for run in &self.runs[self.next..] {
            if at >= range.end {
                break;
            }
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
}
