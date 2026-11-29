//! The page element: lays out blocks, paints them, routes mouse input.
use crate::layout::{Bias, PageLayout};
use crate::style;
use crate::view::{COLUMN, PageView};
use gpui::{
    App, Bounds, ContentMask, CursorStyle, DispatchPhase, Element, ElementId, ElementInputHandler,
    Entity, GlobalElementId, HitboxBehavior, InspectorElementId, IntoElement, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, ScrollWheelEvent, Style,
    TextAlign, Window, fill, point, px, relative, size,
};
use org_edit::{Pos, Selection};

pub struct PageElement {
    view: Entity<PageView>,
}

impl PageElement {
    pub fn new(view: Entity<PageView>) -> Self {
        Self { view }
    }
}

impl IntoElement for PageElement {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

pub struct Prepaint {
    hitbox: gpui::Hitbox,
}

/// Text column width and left offset for a viewport width.
pub fn column(width: Pixels) -> (Pixels, Pixels) {
    let pad = px(48.);
    let w = (width - pad * 2.).min(px(COLUMN)).max(px(120.));
    (w, ((width - w) / 2.).max(px(0.)))
}

impl Element for PageElement {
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
        let previous = self.view.update(cx, |v, _| std::mem::take(&mut v.layout));
        let had = !previous.blocks.is_empty();
        let v = self.view.read(cx);
        // Delimiters show only while the caret rests, so text never shifts
        // under the mouse during a selection.
        let reveal = (v.editor.sel.is_empty() && !v.dragging && !v.vertical_motion)
            .then_some(v.editor.sel.head);
        let layout = PageLayout::compute(&v.editor, width, window, reveal, &v.expanded, previous);
        let first = self.view.update(cx, |v, _| {
            let max = (layout.height - bounds.size.height).max(px(0.));
            let target = v.scroll_target.take();
            let wanted = target.or((v.autoscroll).then_some(v.editor.sel.head));
            if let Some(pos) = wanted
                && let Some((p, h)) = layout.caret(pos)
            {
                let margin = px(48.).min(bounds.size.height / 4.);
                if p.y - margin < v.scroll {
                    v.scroll = p.y - margin;
                } else if p.y + h + margin > v.scroll + bounds.size.height {
                    v.scroll = p.y + h + margin - bounds.size.height;
                }
            }
            v.autoscroll = false;
            v.scroll = v.scroll.clamp(px(0.), max);
            let first = !had && !layout.blocks.is_empty();
            v.layout = layout;
            v.bounds = bounds;
            v.column = left;
            first
        });
        // Popovers anchor to the layout; render the view again once it
        // exists. The view must be notified: a plain redraw reuses it.
        if first {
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
        let focus = self.view.read(cx).focus.clone();
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.view.clone()),
            cx,
        );
        window.set_cursor_style(CursorStyle::IBeam, &prepaint.hitbox);
        window.paint_quad(fill(bounds, style::paper()));
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            paint_page(&self.view, bounds, focus.is_focused(window), window, cx);
        });
        listen(&self.view, prepaint.hitbox.clone(), window);
    }
}

fn paint_page(
    view: &Entity<PageView>,
    bounds: Bounds<Pixels>,
    focused: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let (origin, visible, rects, caret, layout) = view.update(cx, |v, _| {
        let origin = v.to_window(point(px(0.), px(0.)));
        let visible = v.scroll - px(40.)..v.scroll + bounds.size.height + px(40.);
        let rects = v.layout.selection(&v.editor.sel, &v.editor);
        let caret = (focused && v.editor.sel.is_empty())
            .then(|| v.layout.caret(v.editor.sel.head))
            .flatten();
        (origin, visible, rects, caret, std::mem::take(&mut v.layout))
    });
    for q in &layout.quotes {
        if q.callout {
            let bounds = Bounds::from_corners(
                origin + point(q.x - px(10.), q.top - px(8.)),
                origin + point(layout.width + px(10.), q.bottom),
            );
            window.paint_quad(fill(bounds, style::chip()).corner_radii(px(8.)));
        } else {
            let bar = Bounds::from_corners(
                origin + point(q.x + px(4.), q.top - px(2.)),
                origin + point(q.x + px(7.), q.bottom - px(6.)),
            );
            window.paint_quad(fill(bar, style::faint()).corner_radii(px(1.5)));
        }
    }
    for b in layout.blocks.iter().filter(|b| b.boxed) {
        let bounds = Bounds::from_corners(
            origin + point(b.left - px(12.), b.top - px(2.)),
            origin + point(layout.width + px(10.), b.top + b.height + px(8.)),
        );
        window.paint_quad(fill(bounds, style::code_bg()).corner_radii(px(8.)));
    }
    for r in rects {
        window.paint_quad(fill(r + origin, style::selection()));
    }
    for b in &layout.blocks {
        if b.top + b.height < visible.start || b.top > visible.end {
            continue;
        }
        let at = origin + point(b.left, b.top);
        if let Some(g) = &b.gutter {
            let c = origin + point(g.center.x, b.top + g.center.y);
            crate::markers::paint(&g.marker, c, g.size, b.line_height, window, cx);
        }
        for line in &b.lines {
            let at = at + point(px(0.), line.top);
            let _ = line
                .wrapped
                .paint(at, b.line_height, TextAlign::Left, None, window, cx);
        }
        for chip in &b.chips {
            chip.paint(
                chip.bounds + origin + point(px(0.), b.top),
                false,
                window,
                cx,
            );
        }
    }
    if let Some((p, h)) = caret {
        window.paint_quad(fill(
            Bounds::new(origin + p, size(px(1.5), h)),
            style::ink(),
        ));
    }
    view.update(cx, |v, _| v.layout = layout);
}

/// Mouse input for the page. Popovers occlude it: a press or wheel over
/// one is theirs, never the text's below.
fn listen(view: &Entity<PageView>, hitbox: gpui::Hitbox, window: &mut Window) {
    let v = view.clone();
    let over = hitbox.clone();
    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble
            || e.button != MouseButton::Left
            || !over.is_hovered(window)
        {
            return;
        }
        v.update(cx, |v, cx| {
            if v.dismiss(window, cx) {
                return;
            }
            window.focus(&v.focus, cx);
            let p = v.to_page(e.position);
            if let Some((block, kind)) = v.layout.chip_at(p) {
                v.chip_clicked(block, kind, window, cx);
                return;
            }
            if e.click_count == 1
                && !e.modifiers.shift
                && let Some(at) = v.layout.timestamp_at(&v.editor, p)
            {
                v.pick_atom(at, window, cx);
                return;
            }
            // Anything without text of its own opens as its Org text.
            if let Some((i, offset)) = v.layout.raw_at(&v.editor, p) {
                v.edit(cx, |e| {
                    e.open_raw(i, offset);
                });
                return;
            }
            let pos = v.layout.hit(&v.editor, p, Bias::Nearest);
            if let Some(b) = v.layout.block(pos.block)
                && let Some(g) = &b.gutter
                && g.checkbox
                && (p.x - g.center.x).abs() <= g.size / 2. + px(4.)
                && (p.y - b.top - g.center.y).abs() <= g.size / 2. + px(4.)
            {
                v.toggle_checkbox(pos.block, cx);
                return;
            }
            if e.modifiers.secondary()
                && let Some(link) = v.editor.link_at(pos)
            {
                cx.emit(crate::PageEvent::Open(link.target));
                return;
            }
            let before = v.editor.version;
            match e.click_count {
                2 => v.editor.select_word(pos),
                n if n >= 3 => v.editor.select_block(pos),
                _ if e.modifiers.shift => v.select_to(pos, true),
                _ => v.editor.set_selection(Selection::caret(pos)),
            }
            v.dragging = true;
            v.changed(before, false, cx);
        });
    });
    let v = view.clone();
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
        if phase != DispatchPhase::Bubble || !e.dragging() {
            return;
        }
        v.update(cx, |v, cx| {
            if !v.dragging {
                return;
            }
            let p = v.to_page(e.position);
            let pos: Pos = v.layout.hit(&v.editor, p, Bias::Nearest);
            if pos != v.editor.sel.head {
                v.select_to(pos, true);
                let before = v.editor.version;
                v.changed(before, false, cx);
            }
        });
    });
    let v = view.clone();
    window.on_mouse_event(move |_: &MouseUpEvent, _, _, cx| {
        v.update(cx, |v, cx| {
            if v.dragging {
                v.dragging = false;
                cx.notify();
            }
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
