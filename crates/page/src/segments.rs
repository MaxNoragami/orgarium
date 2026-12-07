//! A row's segments: shaped a size and a direction at a time where inline code changes the size, placed in visual order from one bidi reading of the whole line, on one baseline; its graphemes as they place them; and the underlines and strikes drawn across them.
use super::breaker::Wrap;
use super::line::{Cluster, Inks, RowText, Segment, Stroke};
use super::measure::glyphs;
use gpui::{Pixels, ShapedLine, TextRun, px};
use std::ops::Range;
use unicode_bidi::{BidiInfo, Level};
use unicode_segmentation::UnicodeSegmentation;

#[cfg(feature = "probes")]
thread_local! {
    static WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many rows and size changes this thread has looked at to shape rows so far (for tests and tools).
#[cfg(feature = "probes")]
pub fn row_work() -> usize {
    WORK.with(std::cell::Cell::get)
}

/// Where the size changes in a line, at the start of each run set at another size than the one before.
pub(super) fn sizes(runs: &[TextRun], wrap: &Wrap) -> Vec<usize> {
    let mut out = Vec::new();
    let (mut at, mut last) = (0, None);
    for r in runs {
        let size = wrap.size_of(Some(r));
        if last.is_some_and(|l| l != size) {
            out.push(at);
        }
        (at, last) = (at + r.len, Some(size));
    }
    out
}

/// The bidi level of each byte of a line, read once over the whole line as one paragraph; none for a line with nothing set right to left.
pub(super) fn levels(line: &str) -> Vec<Level> {
    if line.is_ascii() {
        return Vec::new();
    }
    let info = BidiInfo::new(line, None);
    if info.has_rtl() {
        info.levels
    } else {
        Vec::new()
    }
}

/// A row to shape: its range in the line, whether a soft wrap ends it, where its hung prefix ends and how far left it starts at least, and the line's size changes, bidi levels, and style runs.
pub(super) struct RowIn<'a> {
    pub range: Range<usize>,
    pub soft: bool,
    pub hang: (usize, Pixels),
    pub sizes: &'a [usize],
    pub levels: &'a [Level],
    pub runs: &'a [TextRun],
    /// Font size of chip-styled pills, centred in the row rather than baseline-aligned.
    pub chip: Option<Pixels>,
    /// Left edge where this row's text starts, from the block's text column.
    pub start_x: Pixels,
}

/// The row over `range` of `drawn`: its hung prefix up to `body` if it is the first, starting at least `reach` left of the text; its text up to the ink, in one segment, or where inline code changes the size, in a segment for each size and direction, placed in visual order; all on one baseline.
pub(super) fn row(
    drawn: &str,
    input: RowIn,
    shape: &mut impl FnMut(Range<usize>) -> (ShapedLine, Inks),
) -> RowText {
    let RowIn {
        range,
        soft,
        hang: (body, reach),
        sizes,
        levels,
        runs,
        chip,
        start_x,
    } = input;
    let from = range.start;
    let stop = range.end.min(drawn.len());
    let ink = if soft {
        from + drawn[from..stop].trim_end().len()
    } else {
        stop
    };
    let mut segments = Vec::new();
    if from == 0 && body > 0 {
        let (shaped, inks) = shape(0..body);
        let x = -shaped.width().max(reach);
        segments.push(segment(0..body, x, shaped, inks));
    }
    let text_from = if from == 0 { body } else { from };
    let cuts =
        &sizes[sizes.partition_point(|&c| c <= text_from)..sizes.partition_point(|&c| c < ink)];
    #[cfg(feature = "probes")]
    WORK.with(|w| w.set(w.get() + 1 + cuts.len()));
    let split = !cuts.is_empty();
    let pieces = match ink > text_from {
        false => Vec::new(),
        true if split => visual(text_from..ink, cuts, levels),
        true => std::iter::once(text_from..ink).collect(),
    };
    let mut x = start_x;
    for piece in pieces {
        let (shaped, inks) = shape(piece.clone());
        let w = shaped.width();
        segments.push(segment(piece, x, shaped, inks));
        x += w;
    }
    let (ascent, descent) = on_one_baseline(&mut segments);
    if let Some(size) = chip {
        let chips = segments.iter_mut().filter(|s| s.shaped.font_size == size);
        chips.for_each(|s| s.drop = px(0.));
    }
    let line_levels = split.then_some(levels);
    let clusters = clusters(drawn, &segments, ink..stop, line_levels, start_x);
    RowText {
        range,
        ink,
        segments,
        clusters,
        strokes: strokes(runs, text_from..ink),
        metrics: (ascent, descent),
        start_x,
    }
}

fn segment(range: Range<usize>, x: Pixels, shaped: ShapedLine, inks: Inks) -> Segment {
    Segment {
        range,
        x,
        drop: px(0.),
        shaped,
        inks,
    }
}

/// Set every segment on the baseline of the tallest: the greatest ascent and descent its shaped glyphs have, fallback faces included. Returns them.
fn on_one_baseline(segments: &mut [Segment]) -> (Pixels, Pixels) {
    let ascent = segments
        .iter()
        .map(|s| s.shaped.ascent)
        .fold(px(0.), Pixels::max);
    let descent = segments
        .iter()
        .map(|s| s.shaped.descent)
        .fold(px(0.), Pixels::max);
    for s in segments.iter_mut() {
        s.drop = (ascent - descent - s.shaped.ascent + s.shaped.descent) / 2.;
    }
    (ascent, descent)
}

/// `range` cut where the size changes and where the bidi level changes, in the order the pieces are drawn left to right: Unicode's rule L2, reversing each run of pieces at or above each odd level down from the highest.
fn visual(range: Range<usize>, cuts: &[usize], levels: &[Level]) -> Vec<Range<usize>> {
    let level = |i: usize| levels.get(i).map_or(0, |l| l.number());
    let mut pieces: Vec<(Range<usize>, u8)> = Vec::new();
    let mut start = range.start;
    let mut next = cuts.iter().copied().peekable();
    for i in range.start + 1..range.end {
        let cut = next.peek() == Some(&i);
        if cut {
            next.next();
        }
        if cut || level(i) != level(i - 1) {
            pieces.push((start..i, level(start)));
            start = i;
        }
    }
    pieces.push((start..range.end, level(start)));
    let high = pieces.iter().map(|p| p.1).max().unwrap_or(0);
    let low = pieces
        .iter()
        .map(|p| p.1)
        .filter(|l| l % 2 == 1)
        .min()
        .unwrap_or(high + 1);
    for at in (low..=high).rev() {
        let mut k = 0;
        while k < pieces.len() {
            let n = pieces[k..].iter().take_while(|p| p.1 >= at).count();
            pieces[k..k + n].reverse();
            k += n.max(1);
        }
    }
    pieces.into_iter().map(|p| p.0).collect()
}

/// The underlines and strikes of `runs` over `range` of the line, each over the text that has the same ones.
fn strokes(runs: &[TextRun], range: Range<usize>) -> Vec<Stroke> {
    let mut out: Vec<Stroke> = Vec::new();
    let mut at = 0;
    for r in runs {
        let (a, b) = (at.max(range.start), (at + r.len).min(range.end));
        at += r.len;
        if a >= b || (r.underline.is_none() && r.strikethrough.is_none()) {
            continue;
        }
        match out.last_mut() {
            Some(s)
                if s.range.end == a
                    && (s.underline, s.strike) == (r.underline, r.strikethrough) =>
            {
                s.range.end = b
            }
            _ => out.push(Stroke {
                range: a..b,
                underline: r.underline,
                strike: r.strikethrough,
            }),
        }
    }
    out
}

/// A row's graphemes in reading order, placed by the glyphs of its `segments`; those in `rest`, the spaces after the ink, take no width. A grapheme is right to left as its segment's text reads on its own, or, where the row is cut into pieces, as `levels` read the whole line.
fn clusters(
    text: &str,
    segments: &[Segment],
    rest: Range<usize>,
    levels: Option<&[Level]>,
    start_x: Pixels,
) -> Vec<Cluster> {
    let mut out = Vec::new();
    for seg in segments {
        let t = &text[seg.range.clone()];
        let own = if levels.is_none() {
            right_to_left(t)
        } else {
            Vec::new()
        };
        let rtl = |i: usize| match levels {
            Some(l) => l.get(seg.range.start + i).is_some_and(|l| l.is_rtl()),
            None => own.get(i).copied().unwrap_or(false),
        };
        let first = out.len();
        out.extend(graphemes(t).map(|(i, len)| Cluster {
            range: seg.range.start + i..seg.range.start + i + len,
            x: px(f32::MAX),
            w: px(0.),
            rtl: rtl(i),
        }));
        let mine = &mut out[first..];
        let ascii = t.is_ascii();
        for (index, x, w) in glyphs(&seg.shaped) {
            let k = if ascii {
                Some(index)
            } else {
                let at = seg.range.start + index;
                mine.partition_point(|c| c.range.start <= at).checked_sub(1)
            };
            if let Some(c) = k.and_then(|k| mine.get_mut(k)) {
                c.x = c.x.min(seg.x + x);
                c.w += w;
            }
        }
    }
    out.sort_by_key(|c| c.range.start);
    out.extend(graphemes(&text[rest.clone()]).map(|(i, len)| Cluster {
        range: rest.start + i..rest.start + i + len,
        x: px(f32::MAX),
        w: px(0.),
        rtl: false,
    }));
    let mut pen = segments.first().map_or(start_x, |s| s.x);
    for c in &mut out {
        if c.x == px(f32::MAX) {
            (c.x, c.w) = (pen, px(0.));
        }
        pen = if c.rtl { c.x } else { c.x + c.w };
    }
    out
}

/// Where each grapheme of `text` starts, and its length; a byte each in ASCII.
fn graphemes(text: &str) -> Box<dyn Iterator<Item = (usize, usize)> + '_> {
    if text.is_ascii() {
        Box::new((0..text.len()).map(|i| (i, 1)))
    } else {
        Box::new(text.grapheme_indices(true).map(|(i, g)| (i, g.len())))
    }
}

/// Whether each byte of `text` is set right to left, as the shaper reads `text` on its own.
fn right_to_left(text: &str) -> Vec<bool> {
    if text.is_ascii() {
        return Vec::new();
    }
    let info = BidiInfo::new(text, None);
    info.levels.iter().map(|l| l.is_rtl()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_go_in_visual_order() {
        let text = "אבג foo דהו";
        let l = levels(text);
        let foo = text.find("foo").unwrap();
        let pieces = visual(0..text.len(), &[foo, foo + 3], &l);
        let words: Vec<&str> = pieces
            .iter()
            .map(|r| text[r.clone()].trim())
            .filter(|w| !w.is_empty())
            .collect();
        assert_eq!(words, ["דהו", "foo", "אבג"]);
        let ltr = visual(0..7, &[2, 4], &[]);
        assert_eq!(ltr, [0..2, 2..4, 4..7]);
    }
}
