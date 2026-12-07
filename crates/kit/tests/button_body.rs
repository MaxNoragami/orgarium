//! A button with custom `body` content and a `lit` layer shown on hover.
use gpui::{
    Context, IntoElement, Modifiers, ParentElement, Render, Styled, TestAppContext,
    VisualTestContext, Window, div, hsla, px, size,
};
use ui_kit::{Button, Controls, Palette, Probed};

fn palette() -> Palette {
    let grey = hsla(0., 0., 0.5, 1.);
    Palette {
        ink: hsla(0., 0., 0.1, 1.),
        muted: grey,
        faint: grey,
        accent: hsla(0.05, 0.6, 0.4, 1.),
        paper: hsla(0., 0., 1., 1.),
        edge: hsla(0., 0., 0.9, 1.),
        ring: hsla(0.05, 0.6, 0.4, 1.),
        on_accent: hsla(0., 0., 1., 1.),
        hover: hsla(0., 0., 0.94, 1.),
        range: grey,
        chosen: (hsla(0.05, 0.55, 0.32, 1.), hsla(0.05, 0.6, 0.93, 1.)),
        font: "Noto Sans",
    }
}

#[derive(Default)]
struct Harness {
    pressed: usize,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Controls::clear(cx);
        let layer = |name: &'static str| div().size(px(18.)).probe(name);
        let button = Button::new("logo", "", palette())
            .label("Logo")
            .body(layer("body"))
            .lit(layer("lit"))
            .on_click(cx.listener(|h, _, _, cx| {
                h.pressed += 1;
                cx.notify();
            }));
        div().size_full().p_4().flex().child(button)
    }
}

fn open(cx: &mut TestAppContext) -> (gpui::Entity<Harness>, &mut VisualTestContext) {
    cx.update(ui_kit::bind_keys);
    let (h, vcx) = cx.add_window_view(|_, _| Harness::default());
    vcx.simulate_resize(size(px(300.), px(200.)));
    vcx.run_until_parked();
    (h, vcx)
}

fn drawn(cx: &mut VisualTestContext, name: &str) -> bool {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|_, cx| Controls::get(cx, name)).is_some()
}

#[gpui::test]
fn the_lit_layer_shows_only_on_hover_and_the_body_always(cx: &mut TestAppContext) {
    let (h, cx) = open(cx);
    assert!(drawn(cx, "body"));
    assert!(!drawn(cx, "lit"), "no lit layer before the first hover");
    let at = cx.update(|_, cx| Controls::get(cx, "logo")).unwrap();
    cx.simulate_mouse_move(at.center(), None, Modifiers::none());
    assert!(drawn(cx, "lit"), "hovered");
    let body = cx.update(|_, cx| Controls::get(cx, "body")).unwrap();
    let lit = cx.update(|_, cx| Controls::get(cx, "lit")).unwrap();
    assert_eq!(body, lit, "the lit layer lies over the body");
    cx.simulate_click(at.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(h.read_with(cx, |h, _| h.pressed), 1);
    let labels = cx.update(|_, cx| cx.global::<Controls>().buttons["logo"].clone());
    assert_eq!(labels.label.as_ref(), "Logo");
}
