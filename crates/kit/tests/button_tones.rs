//! Filled buttons (primary and secondary) are tall enough for descenders; quiet ones keep the compact size.
use gpui::{
    Context, IntoElement, ParentElement, Render, Styled, TestAppContext, Window, div, hsla, px,
    size,
};
use ui_kit::{Button, Controls, Palette};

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

struct Harness;

impl Render for Harness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Controls::clear(cx);
        let p = palette();
        div()
            .flex()
            .items_start()
            .gap_2()
            .child(Button::new("quiet", "Quiet", p))
            .child(Button::new("primary", "Try again", p).primary())
            .child(Button::new("secondary", "Licenses", p).secondary())
    }
}

#[gpui::test]
fn filled_buttons_are_taller_than_quiet_ones(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Harness);
    cx.simulate_resize(size(px(400.), px(200.)));
    cx.run_until_parked();
    let mut height = |name: &str| {
        cx.update(|_, cx| Controls::get(cx, name))
            .unwrap()
            .size
            .height
    };
    assert_eq!(height("quiet"), px(24.));
    assert!(height("primary") >= px(28.));
    assert!(height("secondary") >= px(28.));
}
