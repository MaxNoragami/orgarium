//! Panels that come and go: an area that says when the pointer is over it, and a slide in from the left.
use gpui::{
    Animation, AnimationExt, AnyElement, App, Div, ElementId, InteractiveElement, IntoElement,
    ParentElement, RenderOnce, StatefulInteractiveElement, StyleRefinement, Styled, Window, div,
    ease_out_quint, px,
};
use std::rc::Rc;
use std::time::Duration;

/// How long a panel takes to slide in.
pub const SLIDE: Duration = Duration::from_millis(160);

type OnHover = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// An area that tells `on_hover` when the pointer comes onto it and leaves it.
#[derive(IntoElement)]
pub struct HoverZone {
    id: ElementId,
    base: Div,
    on_hover: OnHover,
}

/// An area named `id` that calls `on_hover` with true as the pointer comes onto it, and false as it leaves.
pub fn hover_zone(
    id: impl Into<ElementId>,
    on_hover: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> HoverZone {
    HoverZone {
        id: id.into(),
        base: div(),
        on_hover: Rc::new(on_hover),
    }
}

impl Styled for HoverZone {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl ParentElement for HoverZone {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.base.extend(elements);
    }
}

impl RenderOnce for HoverZone {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let on_hover = self.on_hover;
        self.base
            .id(self.id)
            .on_hover(move |over, window, cx| on_hover(*over, window, cx))
    }
}

/// `child`, `width` px wide, sliding in from its left edge the first time it is drawn under `id`; at once where the
/// system asks for less motion.
pub fn slide_in(
    id: impl Into<ElementId>,
    width: f32,
    child: impl IntoElement,
    cx: &App,
) -> AnyElement {
    let panel = div().relative().h_full().w(px(width)).child(child);
    if cx.reduce_motion() {
        return panel.into_any_element();
    }
    panel
        .with_animation(
            id,
            Animation::new(SLIDE).with_easing(ease_out_quint()),
            move |d, t| d.left(px(-width * (1. - t))),
        )
        .into_any_element()
}
