//! Measuring a line: each grapheme's width in reading order, from text shaped a piece at a time and kept between layouts; tab stops; style runs taken in order.
use gpui::{Hsla, LineLayout, Pixels, ShapedLine, SharedString, TextRun, Window, px};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

/// The glyphs of one measured piece of text.
pub type Glyphs = Arc<Vec<Glyph>>;

/// Values made by earlier layouts, kept while a layout uses them, so an edit makes again only what it changed.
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
    /// Start a layout: what the last one did not use is dropped after this one.
    pub fn next_round(&self) {
        let now = std::mem::take(&mut *self.now.borrow_mut());
        *self.last.borrow_mut() = now;
    }

    /// Keep `value` under `key` for this layout, as if the last one had made it.
    pub fn offer(&self, key: u64, value: T) {
        if !self.now.borrow().contains_key(&key) {
            self.last.borrow_mut().entry(key).or_insert(value);
        }
    }

    /// The value kept under `key`, made with `make` if no layout has.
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

/// What layouts keep: the glyphs of measured pieces, shaped rows, and each line's rows.
#[derive(Default)]
pub struct Caches {
    pub widths: Kept<Glyphs>,
    pub shapes: Kept<ShapedLine>,
    pub lines: Kept<Arc<Vec<super::line::RowText>>>,
}

impl Caches {
    /// Start a layout.
    pub fn next_round(&self) {
        self.widths.next_round();
        self.shapes.next_round();
        self.lines.next_round();
    }
}

/// A key for `text` set in `runs` at `size`, with `extra` for anything else that changes the result.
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

    /// Whether `i` is a grapheme boundary.
    pub(super) fn is_boundary(&self, i: usize) -> bool {
        self.starts.binary_search(&i).is_ok()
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

/// Tabs in `line` advance to their next stop. A tab is shaped as a glyph on Linux and macOS, and as none on Windows
/// (DirectWrite); either way, what follows it moves to the stop.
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
