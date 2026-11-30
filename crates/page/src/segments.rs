//! A row's segments, shaped a size at a time, and its graphemes as they place them.
use super::breaker::Wrap;
use super::line::{Cluster, RowText, Segment};
use super::measure::glyphs;
use gpui::{Pixels, TextRun, px};
use std::ops::Range;
use unicode_bidi::BidiInfo;
use unicode_segmentation::UnicodeSegmentation;

/// Where each run of a line starts and the size it is set at, where the size changes.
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

/// A row to shape: its range in the line, whether a soft wrap ends it, where its hung prefix ends and how far left it starts at least, and where the size changes in the line.
pub(super) struct RowIn<'a> {
    pub range: Range<usize>,
    pub soft: bool,
    pub hang: (usize, Pixels),
    pub sizes: &'a [usize],
}

/// The row over `range` of `drawn`: its hung prefix up to `body` if it is the first, starting at least `reach` left of the text, its text up to the ink in a segment for each size, and its graphemes as they are placed.
pub(super) fn row(
    drawn: &str,
    RowIn {
        range,
        soft,
        hang: (body, reach),
        sizes,
    }: RowIn,
    shape: &mut impl FnMut(Range<usize>) -> (gpui::ShapedLine, Pixels),
) -> RowText {
    let from = range.start;
    let stop = range.end.min(drawn.len());
    let ink = if soft {
        from + drawn[from..stop].trim_end().len()
    } else {
        stop
    };
    let mut segments = Vec::new();
    if from == 0 && body > 0 {
        let (shaped, drop) = shape(0..body);
        let x = -shaped.width().max(reach);
        segments.push(Segment {
            range: 0..body,
            x,
            drop,
            shaped,
        });
    }
    let text_from = if from == 0 { body } else { from };
    let cuts = sizes.iter().copied().filter(|&c| c > text_from && c < ink);
    let mut x = px(0.);
    let mut at = text_from;
    for end in cuts.chain([ink]).filter(|_| ink > text_from) {
        let (shaped, drop) = shape(at..end);
        let w = shaped.width();
        segments.push(Segment {
            range: at..end,
            x,
            drop,
            shaped,
        });
        (x, at) = (x + w, end);
    }
    let clusters = clusters(drawn, &segments, ink..stop);
    RowText {
        range,
        ink,
        segments,
        clusters,
    }
}

/// A row's graphemes in reading order, placed by the glyphs of its `segments`; those in `rest`, the spaces after the ink, take no width.
fn clusters(text: &str, segments: &[Segment], rest: Range<usize>) -> Vec<Cluster> {
    let mut out = Vec::new();
    for seg in segments {
        let t = &text[seg.range.clone()];
        let rtl = right_to_left(t);
        let first = out.len();
        out.extend(graphemes(t).map(|(i, len)| Cluster {
            range: seg.range.start + i..seg.range.start + i + len,
            x: px(f32::MAX),
            w: px(0.),
            rtl: rtl.get(i).copied().unwrap_or(false),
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
    out.extend(graphemes(&text[rest.clone()]).map(|(i, len)| Cluster {
        range: rest.start + i..rest.start + i + len,
        x: px(f32::MAX),
        w: px(0.),
        rtl: false,
    }));
    let mut pen = segments.first().map_or(px(0.), |s| s.x);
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
