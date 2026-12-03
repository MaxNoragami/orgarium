//! Pill geometry, shared org-modern pill painting, inline code tints, and date picker helpers.
use super::layout::{Block, TextLayout};
use super::view::TextPage;
use crate::chips;
use crate::picker::PickTarget;
use crate::style;
use chrono::NaiveDate;
use gpui::{Bounds, Context, Pixels, Point, Window, fill, point, px};
use org_model::{Moment, Timestamp, When};
use std::ops::Range;

/// The first and last day of a band in the calendar.
type Band = (NaiveDate, NaiveDate);

impl TextPage {
    /// The date the open picker would write, as Org (for tests and tools).
    pub fn picking(&self) -> Option<String> {
        self.picker
            .as_ref()
            .map(|p| org_syntax::write_timestamp(&p.state.stamp))
    }

    /// The open picker's warning line, if it shows one (for tests and tools).
    pub fn picker_warning(&self) -> Option<&'static str> {
        self.picker.as_ref()?.state.warning()
    }

    /// The day under the pointer in the open picker's calendar, and the
    /// days it draws as one band (for tests and tools).
    pub fn picker_days(&self) -> Option<(Option<NaiveDate>, Option<Band>)> {
        let s = &self.picker.as_ref()?.state;
        Some((s.calendar.hovered(), s.band()))
    }

    /// Open the picker on a new date at byte `at`, written there on Done
    /// (for tests and tools; the date keys do the same). An offset inside
    /// a character or past the text opens nothing.
    pub fn insert_date_at(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        if !self.text().is_char_boundary(at) {
            return;
        }
        if let Some((p, h)) = self.layout.caret_at(crate::rows::Spot::at(at)) {
            self.picker_anchor = point(p.x, p.y + h + px(4.));
        }
        let base = Timestamp {
            active: true,
            when: When::At(Moment {
                date: crate::picker::today(),
                time: None,
                until: None,
            }),
            repeater: None,
            warning: None,
        };
        let target = PickTarget::Source { start: at, end: at };
        self.open_picker(target, base, window, cx);
    }

    /// Where the picker's card goes: under the pill it opened on.
    pub(crate) fn picker_at(&self) -> Option<Point<Pixels>> {
        Some(self.to_window(self.picker_anchor))
    }
}

/// Subtle rounded backgrounds behind inline `~code~` and `=verbatim=`, painted below selection highlights.
pub(super) fn paint_code_bg(
    layout: &TextLayout,
    origin: Point<Pixels>,
    visible: &Range<Pixels>,
    window: &mut Window,
) {
    let bg = style::chip();
    for b in layout.blocks_in(visible) {
        let sz = style::code_size(b.style.family, b.style.size);
        for r in &b.code_bg {
            for rect in span_rects(b, r.clone(), sz, px(2.5)) {
                window.paint_quad(fill(rect + origin, bg).corner_radii(px(4.)));
            }
        }
    }
}

/// Paint a block's pills through the shared `chips` pill primitives.
pub(super) fn paint_pills(b: &Block, origin: Point<Pixels>, window: &mut Window) {
    for p in &b.pills {
        for seg in &p.segments {
            let Some(tail) = &seg.tail else {
                for r in pill_rects_sized(b, seg.head.clone(), p.chip_sized, p.pad) {
                    chips::paint_pill(r + origin, p.bg, window);
                }
                continue;
            };
            let head_rects = pill_rects_sized(b, seg.head.clone(), p.chip_sized, px(0.));
            let tail_rects = pill_rects_sized(b, tail.clone(), p.chip_sized, px(0.));
            if head_rects.len() == 1 && tail_rects.len() == 1 {
                chips::paint_split_pill(
                    head_rects[0] + origin,
                    tail_rects[0] + origin,
                    (p.fg, p.bg),
                    window,
                );
            } else {
                for r in head_rects {
                    chips::paint_pill(r + origin, p.bg, window);
                }
                for r in tail_rects {
                    chips::paint_pill(r + origin, p.fg, window);
                }
            }
        }
    }
}

/// Vertical band snugly hugging glyphs of size `sz` around a row's `baseline`, with balanced top and bottom padding.
fn ink_band(baseline: Pixels, lh: Pixels, sz: Pixels, pad: Pixels) -> (Pixels, Pixels) {
    let y0 = (baseline - sz * 0.72 - pad).max(px(0.));
    let y1 = (baseline + sz * 0.25 + pad).min(lh);
    (y0, y1)
}

/// Rectangles covering `r` across every row it touches, snugly hugging `sz` glyphs with horizontal `pad`.
pub(super) fn span_rects(
    b: &Block,
    r: Range<usize>,
    sz: Pixels,
    pad: Pixels,
) -> Vec<Bounds<Pixels>> {
    let lh = b.style.line_height;
    let mut out = Vec::new();
    for l in &b.lines {
        if l.start + l.len <= r.start || l.start >= r.end {
            continue;
        }
        let (a, z) = (
            r.start.saturating_sub(l.start),
            (r.end - l.start).min(l.len),
        );
        for (row, rt) in l.rows.iter().enumerate() {
            let (ra, rz) = (a.max(rt.range.start), z.min(rt.range.end));
            if ra >= rz {
                continue;
            }
            let top = b.top + l.top + lh * row as f32;
            let (band0, band1) = ink_band(rt.baseline(lh), lh, sz, px(2.));
            let (y0, y1) = (top + band0, top + band1);
            for (x0, x1) in l.spans(row, ra, rz) {
                out.push(Bounds::from_corners(
                    point(b.left + x0 - pad, y0),
                    point(b.left + x1 + pad, y1),
                ));
            }
        }
    }
    out
}

/// A pill's pastel with `pad` pixels added on either side, at chip height when `chip_sized` is true.
pub(super) fn pill_rects_sized(
    b: &Block,
    r: Range<usize>,
    chip_sized: bool,
    pad: Pixels,
) -> Vec<Bounds<Pixels>> {
    let lh = b.style.line_height;
    let Some(l) = b.lines.iter().rfind(|l| l.start <= r.start) else {
        return Vec::new();
    };
    let (a, z) = (r.start - l.start, (r.end - l.start).min(l.len));
    let row = l.row_of(a, false);
    let top = b.top + l.top + lh * row as f32;
    let (y0, y1) = match b.chip_top.filter(|_| chip_sized) {
        Some(t) => (top + t, top + t + px(chips::HEIGHT)),
        None => {
            let (b0, b1) = ink_band(l.rows[row].baseline(lh), lh, b.style.size, px(2.));
            (top + b0, top + b1)
        }
    };
    (l.spans(row, a, z).into_iter())
        .map(|(x0, x1)| {
            Bounds::from_corners(point(b.left + x0 - pad, y0), point(b.left + x1 + pad, y1))
        })
        .collect()
}
