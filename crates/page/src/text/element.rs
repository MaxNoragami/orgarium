//! Drawing the page from its layout, and the mouse.
use super::layout::{Row, TextLayout};
use super::view::TextPage;
use crate::element::column;
use crate::menu::MenuHost;
use crate::picker::PickerHost;
use crate::style;
use gpui::{
    App, Bounds, ContentMask, CursorStyle, DispatchPhase, Element, ElementId, ElementInputHandler,
    Entity, GlobalElementId, HitboxBehavior, InspectorElementId, IntoElement, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollWheelEvent,
    Style, TextAlign, Window, fill, point, px, relative, size,
};
use std::ops::Range;

pub struct TextElement {
    view: Entity<TextPage>,
}

impl TextElement {
    pub fn new(view: Entity<TextPage>) -> Self {
        Self { view }
    }
}

impl IntoElement for TextElement {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

pub struct Prepaint {
    hitbox: gpui::Hitbox,
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = Prepaint;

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
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Prepaint {
        let (width, left) = column(bounds.size.width);
        self.view.update(cx, |v, _| {
            if !v.layout.matches_source(&v.editor.note) {
                v.mouse_selection = None;
            }
            let caret_reveal;
            let reveal = if let Some(mouse) = &v.mouse_selection {
                &mouse.reveal
            } else {
                caret_reveal = v.editor.note.reveal_at(v.editor.sel.head);
                &caret_reveal
            };
            v.layout.update(&v.editor.note, reveal, width, window);
            let max = (v.layout.height - bounds.size.height).max(px(0.));
            if v.follow
                && let Some((p, h)) = v.layout.caret(v.editor.sel.head)
            {
                let margin = px(48.).min(bounds.size.height / 4.);
                if p.y - margin < v.scroll {
                    v.scroll = p.y - margin;
                } else if p.y + h + margin > v.scroll + bounds.size.height {
                    v.scroll = p.y + h + margin - bounds.size.height;
                }
            }
            v.follow = false;
            v.scroll = v.scroll.clamp(px(0.), max);
            v.bounds = bounds;
            v.column = left;
        });
        Prepaint {
            hitbox: window.insert_hitbox(bounds, HitboxBehavior::Normal),
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        prepaint: &mut Prepaint,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.view.read(cx).focus.clone();
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.view.clone()),
            cx,
        );
        window.set_cursor_style(CursorStyle::IBeam, &prepaint.hitbox);
        window.paint_quad(fill(bounds, style::paper()));
        let focused = focus.is_focused(window);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            paint(&self.view, bounds, focused, window, cx);
        });
        listen(&self.view, prepaint.hitbox.clone(), window);
    }
}

/// Rectangles covering text range `r`, row by row.
fn selection(layout: &TextLayout, r: Range<usize>, visible: &Range<Pixels>) -> Vec<Bounds<Pixels>> {
    if r.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let rows = layout.rows();
    let first = rows.partition_point(|(top, h, _)| *top + *h < visible.start);
    for &(top, h, row) in rows[first..].iter().take_while(|r| r.0 <= visible.end) {
        let (a, b) = match row {
            Row::Gap(k) => {
                let at = layout.gaps[k].source;
                if r.start <= at && at < r.end {
                    out.push(Bounds::new(point(px(0.), top), size(px(6.), h)));
                }
                continue;
            }
            Row::Text { .. } => (
                layout.offset_in_row(row, px(-10_000.)),
                layout.offset_in_row(row, px(10_000.)),
            ),
        };
        let (s, e) = (a.max(r.start), b.min(r.end));
        if s > e || (s == e && !(r.start <= a && b < r.end)) {
            continue;
        }
        let x = |o: usize| layout.caret(o).map_or(px(0.), |(p, _)| p.x);
        let right = if r.end > b { x(b) + px(6.) } else { x(e) };
        out.push(Bounds::from_corners(
            point(x(s), top),
            point(right.max(x(s)), top + h),
        ));
    }
    out
}

fn paint(
    view: &Entity<TextPage>,
    bounds: Bounds<Pixels>,
    focused: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let (origin, visible, rects, caret, sel, layout) = view.update(cx, |v, _| {
        let origin = v.to_window(point(px(0.), px(0.)));
        let visible = v.scroll - px(40.)..v.scroll + bounds.size.height + px(40.);
        let rects = selection(&v.layout, v.editor.sel.range(), &visible);
        let caret = (focused && v.editor.sel.is_empty() && v.blink.visible())
            .then(|| v.layout.caret_at(v.head()))
            .flatten();
        let sel = v.editor.sel.range();
        (
            origin,
            visible,
            rects,
            caret,
            sel,
            std::mem::take(&mut v.layout),
        )
    });
    paint_backdrops(&layout, origin, window);
    for r in rects {
        window.paint_quad(fill(r + origin, style::selection()));
    }
    let mut painted = view.update(cx, |v, _| v.painted_chips.take());
    if let Some(p) = painted.as_mut() {
        p.clear();
    }
    for b in layout
        .blocks
        .iter()
        .filter(|b| b.top + b.height >= visible.start && b.top <= visible.end)
    {
        let at = origin + point(b.left, b.top);
        for (range, bg) in &b.pills {
            for r in pill_rects(b, range.clone()) {
                window.paint_quad(fill(r + origin, *bg).corner_radii(px(5.)));
            }
        }
        if let Some(g) = &b.gutter {
            let c = origin + point(g.center.x, b.top + g.center.y);
            crate::markers::paint(&g.marker, c, g.size, b.style.line_height, window, cx);
        }
        for line in &b.lines {
            let _ = line.wrapped.paint(
                at + point(px(0.), line.top),
                b.style.line_height,
                TextAlign::Left,
                None,
                window,
                cx,
            );
        }
        let top = origin + point(px(0.), b.top);
        paint_chips(&b.chips, top, &sel, painted.as_mut(), window, cx);
    }
    if let Some((p, h)) = caret {
        window.paint_quad(fill(
            Bounds::new(origin + p, size(px(1.5), h)),
            style::ink(),
        ));
    }
    view.update(cx, |v, _| {
        v.layout = layout;
        v.painted_chips = painted;
    });
}

/// Quote bars and the cards behind code, under everything else.
fn paint_backdrops(layout: &TextLayout, origin: Point<Pixels>, window: &mut Window) {
    for q in &layout.quotes {
        let bar = Bounds::from_corners(
            origin + point(q.x + px(4.), q.top - px(2.)),
            origin + point(q.x + px(7.), q.bottom - px(6.)),
        );
        window.paint_quad(fill(bar, style::faint()).corner_radii(px(1.5)));
    }
    for b in layout.blocks.iter().filter(|b| b.boxed) {
        let r = Bounds::from_corners(
            origin + point(b.left - px(12.), b.top - px(2.)),
            origin + point(layout.width + px(10.), b.top + b.height + px(8.)),
        );
        window.paint_quad(fill(r, style::code_bg()).corner_radii(px(8.)));
    }
}

/// Paint a block's chips at `top`, tinted where `sel` takes them in; with
/// a `record`, add each label with the colours drawn.
fn paint_chips(
    chips: &[crate::chips::Chip],
    top: Point<Pixels>,
    sel: &Range<usize>,
    mut record: Option<&mut super::view::Painted>,
    window: &mut Window,
    cx: &mut App,
) {
    for c in chips {
        let (fg, bg) = c.paint(c.bounds + top, c.selected(sel), window, cx);
        if let Some(r) = record.as_mut() {
            r.push((c.label.text.clone(), fg, bg));
        }
    }
}

/// A widget's pastel: its shown range, a little taller than its text.
pub(super) fn pill_rects(b: &super::layout::Block, r: Range<usize>) -> Vec<Bounds<Pixels>> {
    let pos = |d: usize| {
        let k = b.lines.iter().rposition(|l| l.start <= d).unwrap_or(0);
        let l = &b.lines.get(k)?;
        let p = l
            .wrapped
            .position_for_index(d - l.start, b.style.line_height)?;
        Some(point(b.left + p.x, b.top + l.top + p.y))
    };
    match (pos(r.start), pos(r.end)) {
        (Some(a), Some(z)) if a.y == z.y => {
            let pad = b.style.line_height * 0.14;
            vec![Bounds::from_corners(
                point(a.x, a.y + pad),
                point(z.x, z.y + b.style.line_height - pad),
            )]
        }
        _ => Vec::new(),
    }
}

/// A press on the page: a right press opens the edit menu; a first
/// press closes what is open or works a control; then it selects.
fn press(
    v: &mut TextPage,
    e: &MouseDownEvent,
    window: &mut Window,
    cx: &mut gpui::Context<TextPage>,
) {
    window.focus(&v.focus, cx);
    if v.context.is_some() {
        v.close_context(window, cx);
        if e.button == MouseButton::Left {
            return;
        }
    }
    match e.button {
        MouseButton::Right => return v.context_press(e.position, window, cx),
        MouseButton::Left => {}
        _ => return,
    }
    let first = e.click_count <= 1;
    if v.picker.is_some() {
        v.dismiss_picker(window, cx);
        if first {
            return;
        }
    }
    if !first && v.menu.is_some() {
        v.close_menu(window, cx);
    }
    let shift = e.modifiers.shift;
    if first && (v.menu.is_some() || !shift) && v.menu_press(e.position, window, cx) {
        return;
    }
    if first && !shift && (v.date_press(e.position, window, cx) || v.marker_press(e.position, cx)) {
        return;
    }
    v.mouse_down(e.position, shift, e.click_count, cx);
}

fn listen(view: &Entity<TextPage>, hitbox: gpui::Hitbox, window: &mut Window) {
    let v = view.clone();
    let over = hitbox.clone();
    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !over.is_hovered(window) {
            return;
        }
        v.update(cx, |v, cx| press(v, e, window, cx));
    });
    let v = view.clone();
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
        if phase != DispatchPhase::Bubble || !e.dragging() {
            return;
        }
        v.update(cx, |v, cx| v.mouse_drag(e.position, cx));
    });
    let v = view.clone();
    window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
        if phase != DispatchPhase::Bubble || e.button != MouseButton::Left {
            return;
        }
        v.update(cx, |v, _| v.mouse_up());
    });
    let v = view.clone();
    window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
            return;
        }
        v.update(cx, |v, cx| {
            let d = e.delta.pixel_delta(px(24.));
            let max = (v.layout.height - v.bounds.size.height).max(px(0.));
            v.scroll = (v.scroll - d.y).clamp(px(0.), max);
            cx.notify();
        });
    });
}

impl TextPage {
    /// Rows as drawn: top and height in the page (for tests and tools).
    pub fn rows(&self) -> Vec<(Pixels, Pixels)> {
        self.layout.rows().iter().map(|&(t, h, _)| (t, h)).collect()
    }

    /// Each block's top and height in the page (for tests and tools).
    pub fn block_boxes(&self) -> Vec<(Pixels, Pixels)> {
        self.layout
            .blocks
            .iter()
            .map(|b| (b.top, b.height))
            .collect()
    }

    /// Window point at the middle of chip `n` of block `block`.
    pub fn chip_point(&self, block: usize, n: usize) -> Option<Point<Pixels>> {
        let b = self.layout.blocks.get(block)?;
        let c = b.chips.get(n)?;
        Some(self.to_window(c.bounds.center() + point(px(0.), b.top)))
    }

    /// The row the caret is in, by index into [`Self::rows`].
    pub fn caret_row(&self) -> Option<usize> {
        let (p, h) = self.layout.caret_at(self.head())?;
        let y = p.y + h / 2.;
        self.rows()
            .iter()
            .position(|(t, rh)| y >= *t && y < *t + *rh)
    }

    /// Window point at the middle of row `n`, `x` into the column.
    pub fn row_point(&self, n: usize, x: Pixels) -> Option<Point<Pixels>> {
        let (t, h) = *self.rows().get(n)?;
        Some(self.to_window(point(x, t + h / 2.)))
    }

    /// Text the page shows for the block at text offset `at`.
    pub fn shown_at(&self, at: usize) -> String {
        self.layout
            .blocks
            .iter()
            .find(|b| b.source.start <= at && at <= b.source.end)
            .map_or_else(String::new, |b| b.shown.text.clone())
    }

    /// Window point of text offset `at` (for tests and tools).
    pub fn point_of(&self, at: usize) -> Option<Point<Pixels>> {
        self.layout
            .caret(at)
            .map(|(p, h)| self.to_window(p + point(px(0.), h / 2.)))
    }
}
