//! Measuring a line: each grapheme's width in reading order, from text shaped a piece at a time and kept between layouts; tab stops; style runs taken in order.
use super::line::Cluster;
use gpui::{LineLayout, Pixels, ShapedLine, SharedString, TextRun, Window, px};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

/// The glyphs of one measured piece of text.
pub type Glyphs = Arc<Vec<Glyph>>;

/// The glyphs of text pieces measured by earlier layouts, kept while a layout uses them, so an edit measures again only the piece it is in.
#[derive(Default)]
pub struct Widths {
    now: RefCell<HashMap<u64, Glyphs>>,
    last: RefCell<HashMap<u64, Glyphs>>,
}

impl Widths {
    /// Start a layout: what the last one did not use is dropped after this one.
    pub fn next_round(&self) {
        let now = std::mem::take(&mut *self.now.borrow_mut());
        *self.last.borrow_mut() = now;
    }

    /// The glyphs of `text` in `runs` at `size`, measured with `measure` if no layout has.
    pub(super) fn get(
        &self,
        text: &str,
        runs: &[TextRun],
        size: Pixels,
        measure: impl FnOnce() -> Vec<Glyph>,
    ) -> Glyphs {
        let mut h = std::hash::DefaultHasher::new();
        (text, f32::from(size).to_bits()).hash(&mut h);
        for r in runs {
            (r.len, &r.font).hash(&mut h);
        }
        let key = h.finish();
        if let Some(g) = self.now.borrow().get(&key) {
            return g.clone();
        }
        let found = self.last.borrow_mut().remove(&key);
        let g = found.unwrap_or_else(|| Arc::new(measure()));
        self.now.borrow_mut().insert(key, g.clone());
        g
    }
}

/// `text` shaped with `runs`, unwrapped.
pub(super) fn shape_text(
    text: &str,
    runs: &[TextRun],
    size: Pixels,
    window: &Window,
) -> ShapedLine {
    let text = SharedString::from(text.to_owned());
    window.text_system().shape_line(text, size, runs, None)
}

/// Each grapheme's width in reading order, measured a segment at a time so an edit reshapes only its own word.
pub(super) struct Measure {
    /// Where each grapheme starts, and the line's length last.
    pub(super) starts: Vec<usize>,
    /// The width of everything before each start.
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
        let mut starts: Vec<usize> = if text.is_ascii() {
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
                let k = starts
                    .partition_point(|&s| s <= from + index)
                    .saturating_sub(1);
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
            sum += if text[starts[k]..].starts_with('\t') {
                tabs.advance(sum)
            } else {
                w
            };
            before.push(sum);
        }
        Self { starts, before }
    }

    /// The grapheme boundary at or after `i`, by index.
    pub(super) fn boundary(&self, i: usize) -> usize {
        self.starts.partition_point(|&s| s < i)
    }

    /// The width of everything before `i`.
    pub(super) fn at(&self, i: usize) -> Pixels {
        self.before[self.boundary(i)]
    }

    /// The width of the graphemes from `a` to `b`.
    pub(super) fn width(&self, a: usize, b: usize) -> Pixels {
        self.at(b) - self.at(a)
    }

    /// The graphemes of row `r`, left to right as measured; at a soft wrap the spaces it ends with take no width.
    pub(super) fn clusters(&self, text: &str, r: Range<usize>, soft: bool) -> Vec<Cluster> {
        let ink = r.start + text[r.clone()].trim_end().len();
        let left = self.at(r.start);
        let (first, last) = (self.boundary(r.start), self.boundary(r.end));
        (first..last)
            .map(|k| {
                let range = self.starts[k]..self.starts[k + 1];
                let w = if soft && range.start >= ink {
                    px(0.)
                } else {
                    self.before[k + 1] - self.before[k]
                };
                Cluster {
                    x: self.before[k] - left,
                    w,
                    rtl: false,
                    range,
                }
            })
            .collect()
    }
}

/// Whether a measured chunk ends at break opportunity `o`: decided by the few bytes before it, so an edit moves only the chunk it is in, and a chunk holds about eight words.
pub(super) fn chunk_ends(text: &str, o: usize) -> bool {
    let tail = &text.as_bytes()[o.saturating_sub(6)..o];
    let hash = tail
        .iter()
        .fold(0u32, |h, &b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
    hash % 8 == 0
}

/// Tab stops: `every` apart, counted from `origin` left of where the shaping starts.
#[derive(Clone, Copy, Debug)]
pub struct Tabs {
    pub origin: Pixels,
    pub every: Pixels,
}

impl Tabs {
    /// How far a tab at `x` advances.
    fn advance(&self, x: Pixels) -> Pixels {
        let at = self.origin + x;
        self.every * ((at / self.every).floor() + 1.) - at
    }
}

/// A glyph's text offset, left edge and advance.
pub type Glyph = (usize, Pixels, Pixels);

/// Each glyph's text offset, left edge and advance, in the order the glyphs are stored.
pub(super) fn glyphs(shaped: &ShapedLine) -> Vec<Glyph> {
    let layout: &LineLayout = shaped;
    let mut out: Vec<(usize, Pixels, Pixels)> = (layout.runs.iter())
        .flat_map(|r| r.glyphs.iter().map(|g| (g.index, g.position.x, px(0.))))
        .collect();
    let mut order: Vec<usize> = (0..out.len()).collect();
    order.sort_by(|&a, &b| cmp(out[a].1, out[b].1));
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

/// Tabs in `line` advance to their next stop.
pub(super) fn expand_tabs(line: &mut ShapedLine, tabs: Tabs) {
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
            shift = x + tabs.advance(x) - next;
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

/// Style runs taken range by range, front to back.
pub(super) struct RunCursor<'a> {
    runs: &'a [TextRun],
    next: usize,
    /// Where `runs[next]` starts.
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

    /// The runs over `range`, cut to it; each range starts at or after the last one's start.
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
