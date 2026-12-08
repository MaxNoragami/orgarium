//! A dropdown in a row taller than its button closes on a press anywhere off its button and list.
mod support;
use gpui::{
    Context, IntoElement, Modifiers, MouseButton, ParentElement, Render, Styled, TestAppContext,
    VisualTestContext, Window, div, point, px, size,
};
use support::palette;
use ui_kit::{Controls, Dropdown, Item};

/// A dropdown in a row 160 px tall, which stretches what it holds.
struct Tall;

impl Render for Tall {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Controls::clear(cx);
        let mut list = Dropdown::new("kind", "Type", palette()).current(0);
        for name in ["a", "b"] {
            list = list.item(Item {
                id: format!("kind-{name}").into(),
                label: name.into(),
                about: None,
                tint: None,
            });
        }
        div().p(px(8.)).flex().h(px(160.)).w(px(300.)).child(list)
    }
}

fn listed(cx: &mut VisualTestContext) -> bool {
    cx.run_until_parked();
    cx.update(|_, cx| Controls::get(cx, "kind-a")).is_some()
}

#[gpui::test]
fn a_press_below_the_button_in_a_tall_row_closes_the_list(cx: &mut TestAppContext) {
    cx.update(ui_kit::bind_keys);
    let (_, cx) = cx.add_window_view(|_, _| Tall);
    cx.simulate_resize(size(px(400.), px(400.)));
    cx.run_until_parked();
    let button = cx.update(|_, cx| Controls::get(cx, "kind")).expect("drawn");
    assert!(
        button.bottom() < px(100.),
        "the button keeps its height: {button:?}"
    );
    cx.simulate_click(button.center(), Modifiers::none());
    assert!(listed(cx), "its click opens the list");
    let list = cx.update(|_, cx| Controls::get(cx, "kind-a")).unwrap();
    let below = point(button.center().x, button.bottom() + px(10.));
    assert!(!list.contains(&below), "the press is off the list too");
    cx.simulate_mouse_down(below, MouseButton::Left, Modifiers::none());
    assert!(!listed(cx), "a press below the button closes the list");
    cx.simulate_mouse_up(below, MouseButton::Left, Modifiers::none());
    assert!(!listed(cx));
}
