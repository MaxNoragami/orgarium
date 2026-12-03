//! Pill geometry, two-part org-modern pill painting, inline code tints, and date pill clicks that open the picker.
use super::layout::{Block, TextLayout};
use super::view::TextPage;
use crate::picker::PickTarget;
use crate::style;
use chrono::NaiveDate;
use gpui::{Bounds, Context, Corners, Pixels, Point, Window, fill, point, px};
use org_model::{Moment, Timestamp, When};
use org_text::{Piece, Widget};
use std::ops::Range;

impl TextPage {
    pub(crate) fn date_press(
        &mut self,
        p: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let p = self.to_page(p);
        let hit = self.layout.blocks.iter().enumerate().find_map(|(i, b)| {
            if p.y < b.top || p.y > b.top + b.height {
                return None;
            }
            b.shown.pieces.iter().find_map(|piece| {
                let Piece::Widget { shown, widget, .. } = piece else {
                    return None;
                };
                let source = b.source_of(piece);
                let (target, stamp) = match widget {
                    Widget::Date(stamp) => (
                        PickTarget::Source {
                            start: source.start,
                            end: source.end,
                        },
                        stamp,
                    ),
                    Widget::Planning(kind, stamp) => (
                        PickTarget::Planning {
                            heading: self.editor.heading_of(i)?,
                            kind: *kind,
                        },
                        stamp,
                    ),
                    _ => return None,
                };
                let r = pill_rects(b, shown.clone())
                    .into_iter()
                    .find(|r| r.contains(&p))?;
                Some((target, stamp.clone(), point(r.left(), r.bottom() + px(4.))))
            })
        });
        let Some((target, stamp, at)) = hit else {
            return false;
        };
        self.picker_anchor = at;
        self.open_picker(target, stamp, window, cx);
        true
    }
}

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
        for r in &b.code_bg {
            for rect in span_rects(b, r.clone(), px(1.5)) {
                window.paint_quad(fill(rect + origin, bg).corner_radii(px(4.)));
            }
        }
    }
}

/// Paint a block's pills: single rounded quads, two-part org-modern pills with an inverted tail, or paired range pills.
pub(super) fn paint_pills(b: &Block, origin: Point<Pixels>, window: &mut Window) {
    let rad = px(5.);
    for p in &b.pills {
        for seg in &p.segments {
            let Some(tail) = &seg.tail else {
                for r in pill_rects_sized(b, seg.head.clone(), p.chip_sized, p.pad) {
                    window.paint_quad(fill(r + origin, p.bg).corner_radii(rad));
                }
                continue;
            };
            let head_rects = pill_rects_sized(b, seg.head.clone(), p.chip_sized, px(0.));
            let tail_rects = pill_rects_sized(b, tail.clone(), p.chip_sized, px(0.));
            if head_rects.len() == 1 && tail_rects.len() == 1 {
                let (hr, tr) = (head_rects[0], tail_rects[0]);
                let (hc, tc) = split_corners(rad, hr.left() <= tr.left());
                window.paint_quad(fill(hr + origin, p.bg).corner_radii(hc));
                window.paint_quad(fill(tr + origin, p.fg).corner_radii(tc));
            } else {
                for r in head_rects {
                    window.paint_quad(fill(r + origin, p.bg).corner_radii(rad));
                }
                for r in tail_rects {
                    window.paint_quad(fill(r + origin, p.fg).corner_radii(rad));
                }
            }
        }
    }
}

/// Outer rounded corners and sharp inner seam for a two-part pill.
fn split_corners(r: Pixels, head_left: bool) -> (Corners<Pixels>, Corners<Pixels>) {
    let left = Corners {
        top_left: r,
        top_right: px(0.),
        bottom_right: px(0.),
        bottom_left: r,
    };
    let right = Corners {
        top_left: px(0.),
        top_right: r,
        bottom_right: r,
        bottom_left: px(0.),
    };
    if head_left {
        (left, right)
    } else {
        (right, left)
    }
}

/// Rectangles covering `r` across every row it touches, padded horizontally by `pad`.
fn span_rects(b: &Block, r: Range<usize>, pad: Pixels) -> Vec<Bounds<Pixels>> {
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
            let (y0, y1) = (top + lh * 0.14, top + lh * 0.86);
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

/// A widget's pastel: its shown range, at chip height.
pub(super) fn pill_rects(b: &Block, r: Range<usize>) -> Vec<Bounds<Pixels>> {
    pill_rects_sized(b, r, true, px(0.))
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
        Some(t) => (top + t, top + t + px(crate::chips::HEIGHT)),
        None => (top + lh * 0.14, top + lh * 0.86),
    };
    (l.spans(row, a, z).into_iter())
        .map(|(x0, x1)| {
            Bounds::from_corners(point(b.left + x0 - pad, y0), point(b.left + x1 + pad, y1))
        })
        .collect()
}
