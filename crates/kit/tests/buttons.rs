//! Filled button sizes, and a button with custom `body` content and a `lit` layer shown on hover.
mod support;
use gpui::{
    Context, IntoElement, Modifiers, ParentElement, Render, Styled, TestAppContext, Window, div,
    px, size,
};
use support::{bounds, click, palette};
use ui_kit::{Button, Controls, Probed};

#[derive(Default)]
struct Harness {
    pressed: usize,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Controls::clear(cx);
        let p = palette();
        let layer = |name: &'static str| div().size(px(18.)).probe(name);
        let logo = Button::new("logo", "", p)
            .label("Logo")
            .body(layer("body"))
            .lit(layer("lit"))
            .on_click(cx.listener(|h, _, _, _| h.pressed += 1));
        div()
            .flex()
            .items_start()
            .gap_2()
            .child(Button::new("quiet", "Quiet", p))
            .child(Button::new("primary", "Try again", p).primary())
            .child(Button::new("secondary", "Licenses", p).secondary())
            .child(logo)
    }
}

fn open(cx: &mut TestAppContext) -> (gpui::Entity<Harness>, gpui::VisualTestContext) {
    let (h, vcx) = cx.add_window_view(|_, _| Harness::default());
    vcx.simulate_resize(size(px(500.), px(200.)));
    vcx.run_until_parked();
    (h, vcx.clone())
}

#[gpui::test]
fn filled_buttons_are_taller_than_quiet_ones(cx: &mut TestAppContext) {
    let (_, mut cx) = open(cx);
    let mut height = |name| bounds(&mut cx, name).unwrap().size.height;
    assert_eq!(height("quiet"), px(24.));
    assert!(height("primary") >= px(28.) && height("secondary") >= px(28.));
}

#[gpui::test]
fn the_lit_layer_shows_over_the_body_only_once_hovered(cx: &mut TestAppContext) {
    let (h, mut cx) = open(cx);
    assert!(bounds(&mut cx, "body").is_some());
    assert!(
        bounds(&mut cx, "lit").is_none(),
        "none before the first hover"
    );
    let at = bounds(&mut cx, "logo").unwrap();
    cx.simulate_mouse_move(at.center(), None, Modifiers::none());
    assert_eq!(
        bounds(&mut cx, "lit"),
        bounds(&mut cx, "body"),
        "over the body"
    );
    click(&mut cx, "logo");
    assert_eq!(h.read_with(&cx, |h, _| h.pressed), 1);
    let labels = cx.update(|_, cx| cx.global::<Controls>().buttons["logo"].clone());
    assert_eq!(labels.label.as_ref(), "Logo");
}
