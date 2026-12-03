//! Drawing the page from its layout, and the mouse.
use super::layout::TextLayout;
use super::view::TextPage;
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

thread_local! {
    static PREPAINTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many frames this thread's pages have laid out (for tests and tools).
pub fn prepaints() -> usize {
    PREPAINTS.with(std::cell::Cell::get)
}

/// The widest the text column grows.
const COLUMN: f32 = 700.;

/// Text column width and left offset for a viewport width.
fn column(width: Pixels) -> (Pixels, Pixels) {
    let pad = px(48.);
    let w = (width - pad * 2.).min(px(COLUMN)).max(px(120.));
    (w, ((width - w) / 2.).max(px(0.)))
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
        PREPAINTS.with(|n| n.set(n.get() + 1));
        let (width, left) = column(bounds.size.width);
        let moved = self.view.update(cx, |v, _| {
            let scrolled = v.scroll;
            v.bounds = bounds;
            v.column = left;
            if !v.layout.matches_source(&v.editor.note) {
                v.mouse_selection = None;
            }
            let lay_out = |v: &mut TextPage, window: &mut Window| {
                let reveal = match &v.mouse_selection {
                    Some(mouse) => mouse.reveal.clone(),
                    None => v.editor.note.reveal_at(v.editor.sel.head),
                };
                v.layout.update(&v.editor.note, &reveal, width, window);
                let max = (v.layout.height - bounds.size.height).max(px(0.));
                v.scroll = v.scroll.clamp(px(0.), max);
            };
            lay_out(v, window);
            if v.settle_drag() {
                lay_out(v, window);
            }
            let again = v.drag_unsettled();
            let max = (v.layout.height - bounds.size.height).max(px(0.));
            if v.follow
                && let Some((p, h)) = v.layout.caret_at(v.head())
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
            v.scroll != scrolled || again
        });
        if moved {
            let view = self.view.clone();
            cx.defer(move |cx| view.update(cx, |_, cx| cx.notify()));
        }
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
        let (focus, fill_bg) = {
            let v = self.view.read(cx);
            (v.focus.clone(), v.fill_bg)
        };
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.view.clone()),
            cx,
        );
        window.set_cursor_style(CursorStyle::IBeam, &prepaint.hitbox);
        if fill_bg {
            window.paint_quad(fill(bounds, style::paper()));
        }
        let focused = focus.is_focused(window);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            paint(&self.view, bounds, focused, window, cx);
        });
        listen(&self.view, prepaint.hitbox.clone(), window);
    }
}

fn paint(
    view: &Entity<TextPage>,
    bounds: Bounds<Pixels>,
    focused: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let (origin, visible, rects, caret, sel, hover, layout) = view.update(cx, |v, _| {
        let origin = v.to_window(point(px(0.), px(0.)));
        let visible = v.scroll - px(40.)..v.scroll + bounds.size.height + px(40.);
        let rects = v.layout.selection(v.editor.sel.range(), &visible);
        let caret = (focused && v.editor.sel.is_empty() && v.blink.visible())
            .then(|| v.layout.caret_at(v.head()))
            .flatten();
        let sel = v.editor.sel.range();
        v.painted_hover = None;
        let hover = v.paint_hover();
        let layout = std::mem::take(&mut v.layout);
        (origin, visible, rects, caret, sel, hover, layout)
    });
    if let Some(r) = hover {
        window.paint_quad(fill(r + origin, style::hover()).corner_radii(px(6.)));
    }
    paint_backdrops(&layout, origin, &visible, window);
    for r in rects {
        let on = layout.quote_under(r.center());
        let tint = on.map_or_else(style::selection, |q| {
            style::selection_over(style::quote_fill(q.shade))
        });
        window.paint_quad(fill(r + origin, tint));
    }
    let (mut painted, mut texts) = view.update(cx, |v, _| v.take_records());
    for b in layout.blocks_in(&visible) {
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
        let lh = b.style.line_height;
        for (n, rows) in layout.lines_in(b, visible.clone()) {
            let line = &b.lines[n];
            for r in rows {
                let row = &line.rows[r];
                let top = at + point(px(0.), line.top + lh * r as f32);
                for seg in &row.segments {
                    let origin = top + point(seg.x, seg.drop);
                    let _ = seg
                        .shaped
                        .paint(origin, lh, TextAlign::Left, None, window, cx);
                    if let Some(t) = texts.as_mut() {
                        crate::probes::inks(seg, t);
                    }
                }
                paint_strokes(row, top, lh, window);
            }
        }
        let top = origin + point(px(0.), b.top);
        paint_chips(
            &b.chips,
            top,
            (&sel, b.source.start),
            painted.as_mut(),
            window,
            cx,
        );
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
        v.painted_text = texts;
    });
}

/// The underlines and strikes of `row`, whose top left is at `top`: one height across the row, whatever size each segment is set at.
fn paint_strokes(row: &super::line::RowText, top: Point<Pixels>, lh: Pixels, window: &mut Window) {
    for stroke in &row.strokes {
        let spans = row.stroke_spans(stroke);
        if let Some(u) = &stroke.underline {
            let y = row.stroke_y(lh, true);
            for (a, b) in &spans {
                window.paint_underline(top + point(*a, y), *b - *a, u);
            }
        }
        if let Some(s) = &stroke.strike {
            let y = row.stroke_y(lh, false);
            for (a, b) in &spans {
                window.paint_strikethrough(top + point(*a, y), *b - *a, s);
            }
        }
    }
}

/// The cards behind quotes and code, under everything else: outer quotes first, so a nested one lies over its own.
fn paint_backdrops(
    layout: &TextLayout,
    origin: Point<Pixels>,
    visible: &Range<Pixels>,
    window: &mut Window,
) {
    let shown = |top: Pixels, bottom: Pixels| bottom >= visible.start && top <= visible.end;
    for q in layout.quotes.iter() {
        let (top, bottom) = (q.top.px(), q.bottom.px());
        if !shown(top, bottom) {
            continue;
        }
        let card = Bounds::from_corners(origin + point(q.x, top), origin + point(q.right, bottom));
        window.paint_quad(fill(card, style::quote_fill(q.shade)).corner_radii(px(8.)));
    }
    for b in layout.blocks_in(visible).iter().filter(|b| b.boxed()) {
        let x = b.place.indent.unwrap_or_default();
        let (_, right) = super::quotes::card(b.cards() + 1, x, layout.width);
        let r = Bounds::from_corners(
            origin + point(b.left - px(12.), b.top - px(2.)),
            origin + point(right, b.top + b.height + px(8.)),
        );
        window.paint_quad(fill(r, style::code_bg()).corner_radii(px(8.)));
    }
}

/// Paint the chips of a block that starts at `base` at `top`, tinted where `sel` takes them in; with a `record`, add each label with the colours drawn.
fn paint_chips(
    chips: &[crate::chips::Chip],
    top: Point<Pixels>,
    (sel, base): (&Range<usize>, usize),
    mut record: Option<&mut super::view::Painted>,
    window: &mut Window,
    cx: &mut App,
) {
    for c in chips {
        let (fg, bg) = c.paint(c.bounds + top, c.selected(sel, base), window, cx);
        if let Some(r) = record.as_mut() {
            r.push((c.label.text.clone(), fg, bg));
        }
    }
}

/// A widget's pastel: its shown range, a little taller than its text.
pub(super) fn pill_rects(b: &super::layout::Block, r: Range<usize>) -> Vec<Bounds<Pixels>> {
    let lh = b.style.line_height;
    let Some(l) = b.lines.iter().rfind(|l| l.start <= r.start) else {
        return Vec::new();
    };
    let (a, z) = (r.start - l.start, (r.end - l.start).min(l.len));
    let row = l.row_of(a, false);
    let top = b.top + l.top + lh * row as f32;
    let (y0, y1) = match b.chip_top {
        Some(t) => (top + t, top + t + px(crate::chips::HEIGHT)),
        None => (top + lh * 0.14, top + lh * 0.86),
    };
    (l.spans(row, a, z).into_iter())
        .map(|(x0, x1)| Bounds::from_corners(point(b.left + x0, y0), point(b.left + x1, y1)))
        .collect()
}

/// A press on the page: a side button is the app's and leaves the focus where it is; a right press opens the edit menu; a first press closes what is open or works a control; then it selects.
fn press(
    v: &mut TextPage,
    e: &MouseDownEvent,
    window: &mut Window,
    cx: &mut gpui::Context<TextPage>,
) {
    if let MouseButton::Navigate(_) = e.button {
        return window.prevent_default();
    }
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
    if v.dismiss_link_field(window, cx) && first {
        return;
    }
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
    if first && e.modifiers.secondary() && v.follow_link_at(e.position, cx) {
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
    let over = hitbox.clone();
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        let at = over.is_hovered(window).then_some(e.position);
        v.update(cx, |v, cx| {
            if e.dragging() {
                v.mouse_drag(e.position, cx);
            }
            v.hover(at, cx);
        });
    });
    let v = view.clone();
    let over = hitbox.clone();
    window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || e.button != MouseButton::Left {
            return;
        }
        let at = over.is_hovered(window).then_some(e.position);
        v.update(cx, |v, cx| {
            v.mouse_up();
            v.hover(at, cx);
            cx.notify();
        });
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
