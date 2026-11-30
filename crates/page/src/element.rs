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
        let rects = v.layout.selection(v.editor.sel.range(), &visible);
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
    paint_backdrops(&layout, origin, &visible, window);
    for r in rects {
        window.paint_quad(fill(r + origin, style::selection()));
    }
    let mut painted = view.update(cx, |v, _| v.painted_chips.take());
    if let Some(p) = painted.as_mut() {
        p.clear();
    }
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
                for seg in &line.rows[r].segments {
                    let origin = at + point(seg.x, line.top + lh * r as f32);
                    let _ = seg
                        .shaped
                        .paint(origin, lh, TextAlign::Left, None, window, cx);
                }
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
    });
}

/// Quote bars and the cards behind code, under everything else.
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
        let bar = Bounds::from_corners(
            origin + point(q.x + px(4.), top - px(2.)),
            origin + point(q.x + px(7.), bottom - px(6.)),
        );
        window.paint_quad(fill(bar, style::faint()).corner_radii(px(1.5)));
    }
    for b in layout.blocks_in(visible).iter().filter(|b| b.boxed) {
        let r = Bounds::from_corners(
            origin + point(b.left - px(12.), b.top - px(2.)),
            origin + point(layout.width + px(10.), b.top + b.height + px(8.)),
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
    let (top, pad) = (b.top + l.top + lh * row as f32, lh * 0.14);
    (l.spans(row, a, z).into_iter())
        .map(|(x0, x1)| {
            Bounds::from_corners(
                point(b.left + x0, top + pad),
                point(b.left + x1, top + lh - pad),
            )
        })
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
        window.prevent_default();
        return;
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
        v.update(cx, |v, cx| {
            v.mouse_up();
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

impl TextPage {
    /// Rows as drawn: top and height in the page (for tests and tools).
    pub fn rows(&self) -> Vec<(Pixels, Pixels)> {
        self.layout.rows().iter().map(|&(t, h, _)| (t, h)).collect()
    }

    /// The selection as drawn: each rectangle's left, top, right and bottom in the page (for tests and tools).
    pub fn selection_boxes(&self) -> Vec<[Pixels; 4]> {
        let all = px(f32::MIN)..px(f32::MAX);
        let rects = self.layout.selection(self.editor.sel.range(), &all);
        rects
            .into_iter()
            .map(|r| [r.left(), r.top(), r.right(), r.bottom()])
            .collect()
    }

    /// The text each row shows, top to bottom; blank lines show nothing (for tests and tools).
    pub fn row_texts(&self) -> Vec<String> {
        let rows = self.layout.rows().into_iter();
        rows.map(|(_, _, row)| match row {
            super::layout::Row::Text { block, line, row } => {
                let b = &self.layout.blocks[block];
                let l = &b.lines[line];
                let r = &l.rows[row].range;
                b.shown.text[l.start + r.start..l.start + r.end].to_owned()
            }
            super::layout::Row::Gap(_) => String::new(),
        })
        .collect()
    }

    /// How many rows the page has looked at so far, to find one or to paint (for tests and tools).
    pub fn rows_looked_at(&self) -> usize {
        self.layout.looked.get()
    }

    /// Where each row's text starts across the column, top to bottom; blank lines start at the column's edge (for tests and tools).
    pub fn row_lefts(&self) -> Vec<Pixels> {
        let rows = self.layout.rows().into_iter();
        rows.map(|(_, _, row)| match row {
            super::layout::Row::Text { block, line, row } => {
                let b = &self.layout.blocks[block];
                let l = &b.lines[line];
                b.left + l.x(row, l.rows[row].range.start)
            }
            super::layout::Row::Gap(_) => px(0.),
        })
        .collect()
    }

    /// The marker drawn in the margin of the block at text offset `at`, named, and the window point at its centre (for tests and tools).
    pub fn margin_marker(&self, at: usize) -> Option<(String, Point<Pixels>)> {
        use crate::markers::Marker;
        let b = self.layout.blocks.iter().find(|b| b.source.contains(&at))?;
        let g = b.gutter.as_ref()?;
        let name = match &g.marker {
            Marker::Heading(level) => format!("heading {level}"),
            Marker::Bullet(depth) => format!("bullet {depth}"),
            Marker::Check(c) => format!("check {c}"),
            Marker::Number(label) => label.text.to_string(),
        };
        Some((name, self.to_window(g.center + point(px(0.), b.top))))
    }

    /// The pastels drawn behind widgets, in window coordinates (for tests and tools).
    pub fn pills_drawn(&self) -> Vec<Bounds<Pixels>> {
        let blocks = self.layout.blocks.iter();
        let rects = blocks.flat_map(|b| {
            b.pills
                .iter()
                .flat_map(move |(r, _)| pill_rects(b, r.clone()))
        });
        rects
            .map(|r| Bounds::new(self.to_window(r.origin), r.size))
            .collect()
    }

    /// Each quote bar's top, bottom and left in the page, top to bottom (for tests and tools).
    pub fn quote_bars(&self) -> Vec<[Pixels; 3]> {
        let mut bars: Vec<[Pixels; 3]> = (self.layout.quotes.iter())
            .map(|q| [q.top.px(), q.bottom.px(), q.x])
            .collect();
        bars.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        bars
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
