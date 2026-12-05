//! The text field: typing changes its value and says so.
use gpui::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, TestAppContext,
    Window, div, hsla, px, size,
};
use ui_kit::{InputEvent, InputState, Palette, field};

fn palette() -> Palette {
    let grey = hsla(0., 0., 0.5, 1.);
    Palette {
        ink: hsla(0., 0., 0.1, 1.),
        muted: grey,
        faint: grey,
        accent: hsla(0.05, 0.6, 0.4, 1.),
        paper: hsla(0., 0., 1., 1.),
        edge: hsla(0., 0., 0.85, 1.),
        ring: hsla(0.05, 0.6, 0.4, 1.),
        on_accent: hsla(0., 0., 1., 1.),
        hover: hsla(0., 0., 0.94, 1.),
        range: grey,
        chosen: (hsla(0.05, 0.55, 0.32, 1.), hsla(0.05, 0.6, 0.93, 1.)),
        font: "Noto Sans",
    }
}

struct Harness {
    input: Entity<InputState>,
    changes: usize,
}

impl Render for Harness {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(field(&self.input, &palette(), window, cx))
    }
}

#[gpui::test]
fn typing_in_the_field_changes_its_value_and_says_so(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_base::init(cx);
        ui_kit::bind_keys(cx);
    });
    let (h, cx) = cx.add_window_view(|window, cx| {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter"));
        cx.subscribe(&input, |h: &mut Harness, _, e: &InputEvent, _| {
            if matches!(e, InputEvent::Change) {
                h.changes += 1;
            }
        })
        .detach();
        input.update(cx, |i, cx| i.focus(window, cx));
        Harness { input, changes: 0 }
    });
    cx.simulate_resize(size(px(300.), px(100.)));
    cx.simulate_input("oat");
    cx.run_until_parked();
    let (value, changes) = h.read_with(cx, |h, cx| (h.input.read(cx).value(), h.changes));
    assert_eq!(value.as_ref(), "oat");
    assert_eq!(changes, 3);
}
