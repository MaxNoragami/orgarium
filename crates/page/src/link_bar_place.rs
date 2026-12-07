//! Deferred placement of the link bar, read from the current frame's layout after `TextElement::prepaint`.
use super::rows::Spot;
use super::view::TextPage;
use gpui::{
    AnyElement, App, Bounds, Display, Element, ElementId, Entity, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, Position, Size, Style, Window, point, px,
};
use org_text::Link;
use std::cell::Cell;
use std::rc::Rc;

/// Space between the bar and the text it stands next to.
const GAP: f32 = 4.;
/// Margin kept between the bar and the window's edges.
const MARGIN: f32 = 8.;

/// An element placed in `prepaint` (inside `deferred`) once `TextElement` has laid out the current frame.
pub(crate) struct Placed {
    view: Entity<TextPage>,
    link: Link,
    from_caret: bool,
    bar_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    child: AnyElement,
    shown: bool,
}

impl Placed {
    pub(crate) fn new(
        view: Entity<TextPage>,
        link: Link,
        from_caret: bool,
        bar_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
        child: AnyElement,
    ) -> Self {
        Self {
            view,
            link,
            from_caret,
            bar_bounds,
            child,
            shown: false,
        }
    }
}

impl IntoElement for Placed {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Placed {
    type RequestLayoutState = LayoutId;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, LayoutId) {
        let child_id = self.child.request_layout(window, cx);
        let style = Style {
            position: Position::Absolute,
            display: Display::Flex,
            ..Style::default()
        };
        (window.request_layout(style, [child_id], cx), child_id)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        child_id: &mut LayoutId,
        window: &mut Window,
        cx: &mut App,
    ) {
        let bar = window.layout_bounds(*child_id).size;
        let placed =
            self.view
                .read(cx)
                .bar_rect(&self.link, self.from_caret, bar, window.viewport_size());
        self.bar_bounds.set(placed);
        let Some(desired) = placed else {
            self.shown = false;
            return;
        };
        self.shown = true;
        let offset = point(
            (desired.origin.x - bounds.origin.x).round(),
            (desired.origin.y - bounds.origin.y).round(),
        );
        window.with_element_offset(offset, |window| self.child.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut LayoutId,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.shown {
            self.child.paint(window, cx);
        }
    }
}

impl TextPage {
    /// Where the link bar of size `bar` goes in the window, from the current layout: above the link's first row when room exists; else beside the row or below shifted clear of the next row's text so it covers neither.
    pub(crate) fn bar_rect(
        &self,
        link: &Link,
        from_caret: bool,
        bar: Size<Pixels>,
        viewport: Size<Pixels>,
    ) -> Option<Bounds<Pixels>> {
        let (start_p, _) = self.layout.caret(link.range.start)?;
        let start_x = self.to_window(start_p).x;
        let (start_top, start_bottom) = self.row_band(Spot::at(link.range.start))?;
        let (_, mut end_bottom) = self.row_band(Spot {
            at: link.range.end,
            end: true,
        })?;
        if from_caret && let Some((_, caret_bottom)) = self.row_band(self.head()) {
            end_bottom = end_bottom.max(caret_bottom);
        }
        if end_bottom <= self.bounds.top() || start_top >= self.bounds.bottom() {
            return None;
        }
        let margin = px(MARGIN);
        let max_x = (viewport.width - margin - bar.width).max(margin);
        let clamp_x = |x: Pixels| x.clamp(margin, max_x);

        // 1. Above the link's first row when it fits inside the page.
        let above_y = start_top - px(GAP) - bar.height;
        if above_y >= self.bounds.top() && start_top <= self.bounds.bottom() {
            return Some(Bounds::new(point(clamp_x(start_x), above_y), bar));
        }

        // 2. Beside the link's row (right of its text) when near the top without room above.
        let beside_y =
            (start_bottom - bar.height).clamp(self.bounds.top(), start_top.max(self.bounds.top()));
        if beside_y + bar.height <= self.bounds.bottom() {
            let spans = self.band_spans(beside_y, beside_y + bar.height);
            let right = spans.iter().map(|&(_, z)| z).reduce(Pixels::max);
            let x = right.map_or(clamp_x(start_x), |r| r + px(GAP));
            if x + bar.width <= viewport.width - margin {
                return Some(Bounds::new(point(x, beside_y), bar));
            }
        }

        // 3. Below the link (and caret), shifted clear of the next row's text when possible.
        let below_y = end_bottom + px(GAP);
        if below_y > self.bounds.bottom() {
            return None;
        }
        let max_y = (viewport.height - margin - bar.height).max(self.bounds.top());
        let y = below_y.min(max_y);
        let spans = self.band_spans(y, y + bar.height);
        let x0 = clamp_x(start_x);
        let hits = |x: Pixels| spans.iter().any(|&(a, z)| x < z && x + bar.width > a);
        let x = if !hits(x0) {
            x0
        } else if let Some(r) = spans.iter().map(|&(_, z)| z).reduce(Pixels::max)
            && r + px(GAP) + bar.width <= viewport.width - margin
        {
            r + px(GAP)
        } else if let Some(l) = spans.iter().map(|&(a, _)| a).reduce(Pixels::min)
            && l - px(GAP) - bar.width >= margin
        {
            l - px(GAP) - bar.width
        } else {
            x0
        };
        Some(Bounds::new(point(x, y), bar))
    }

    /// Window top and bottom of the drawn row holding `s`.
    fn row_band(&self, s: Spot) -> Option<(Pixels, Pixels)> {
        let b = self
            .layout
            .block_holding(s.at)
            .filter(|b| !b.lines.is_empty())?;
        let d = b.to_shown(s.at);
        let line = &b.lines[b.lines.iter().rposition(|l| l.start <= d).unwrap_or(0)];
        let local = (d - line.start).min(line.len);
        let r = line.row_of(local, s.end);
        let lh = b.style.line_height;
        let top = self
            .to_window(point(px(0.), b.top + line.top + lh * r as f32))
            .y;
        Some((top, top + lh))
    }

    /// Window `(left, right)` spans of every row's drawn text and chips overlapping `[win_top, win_bottom]`.
    fn band_spans(&self, win_top: Pixels, win_bottom: Pixels) -> Vec<(Pixels, Pixels)> {
        let p0 = self.to_page(point(px(0.), win_top)).y;
        let p1 = self.to_page(point(px(0.), win_bottom)).y;
        let eps = px(0.5);
        let mut out = Vec::new();
        for b in self.layout.blocks_in(&(p0..p1)) {
            let lh = b.style.line_height;
            for line in &b.lines {
                for (r, row) in line.rows.iter().enumerate() {
                    let top = b.top + line.top + lh * r as f32;
                    if top + lh <= p0 + eps || top >= p1 - eps {
                        continue;
                    }
                    let mut left: Option<Pixels> = None;
                    let mut right: Option<Pixels> = None;
                    for c in row.clusters.iter().filter(|c| c.w > px(0.)) {
                        let (a, z) = (b.left + c.x, b.left + c.x + c.w);
                        left = Some(left.map_or(a, |l| l.min(a)));
                        right = Some(right.map_or(z, |r| r.max(z)));
                    }
                    let (rt, rb) = (line.top + lh * r as f32, line.top + lh * (r + 1) as f32);
                    for c in &b.chips {
                        if c.bounds.bottom() > rt + eps && c.bounds.top() < rb - eps {
                            let (a, z) = (c.bounds.left(), c.bounds.right());
                            left = Some(left.map_or(a, |l| l.min(a)));
                            right = Some(right.map_or(z, |r| r.max(z)));
                        }
                    }
                    if let (Some(a), Some(z)) = (left, right) {
                        out.push((
                            self.to_window(point(a, px(0.))).x,
                            self.to_window(point(z, px(0.))).x,
                        ));
                    }
                }
            }
        }
        out
    }
}
