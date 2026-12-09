use crate::probe::Probed;
use gpui::{
    Animation, AnimationExt, AnyElement, App, AppContext, Div, ElementId, InteractiveElement,
    IntoElement, ParentElement, Pixels, RenderOnce, SharedString, StatefulInteractiveElement,
    StyleRefinement, Styled, Window, div, ease_out_quint, px,
};
use std::rc::Rc;
use std::time::Duration;

pub const SLIDE: Duration = Duration::from_millis(160);

type OnHover = Rc<dyn Fn(bool, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct HoverZone {
    id: ElementId,
    base: Div,
    on_hover: OnHover,
}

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

pub const FADE: Duration = Duration::from_millis(140);

pub fn presence(id: impl Into<ElementId>, shown: bool, window: &mut Window, cx: &mut App) -> f32 {
    let policy = gpui_base::motion::Transition::new(FADE).ease(ease_out_quint());
    let target = if shown { 1. } else { 0. };
    let at = gpui_base::motion::transition((id.into(), "presence"), px(target), policy, window, cx);
    f32::from(at)
}

pub fn enter(id: impl Into<ElementId>, rise: f32, child: impl IntoElement, cx: &App) -> AnyElement {
    let panel = div().relative().size_full().child(child);
    if cx.reduce_motion() {
        return panel.into_any_element();
    }
    panel
        .with_animation(
            id,
            Animation::new(SLIDE).with_easing(ease_out_quint()),
            move |d, t| d.top(px(rise * (1. - t))).opacity(t),
        )
        .into_any_element()
}

struct Gripped;

impl gpui::Render for Gripped {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
    }
}

type OnMove = Rc<dyn Fn(Pixels, &mut Window, &mut App)>;
type OnLet = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Grip {
    id: SharedString,
    base: Div,
    on_move: OnMove,
    on_let: OnLet,
}

pub fn grip(
    id: impl Into<SharedString>,
    on_move: impl Fn(Pixels, &mut Window, &mut App) + 'static,
    on_let: impl Fn(&mut Window, &mut App) + 'static,
) -> Grip {
    Grip {
        id: id.into(),
        base: div(),
        on_move: Rc::new(on_move),
        on_let: Rc::new(on_let),
    }
}

impl Styled for Grip {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for Grip {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (on_move, up, out) = (self.on_move, self.on_let.clone(), self.on_let);
        self.base
            .id(self.id.clone())
            .probe(self.id)
            .cursor_col_resize()
            .on_drag(Gripped, |_, _, _, cx| cx.new(|_| Gripped))
            .on_drag_move::<Gripped>(move |e, window, cx| on_move(e.event.position.x, window, cx))
            .on_mouse_up(gpui::MouseButton::Left, move |_, window, cx| up(window, cx))
            .on_mouse_up_out(gpui::MouseButton::Left, move |_, window, cx| {
                out(window, cx)
            })
    }
}
