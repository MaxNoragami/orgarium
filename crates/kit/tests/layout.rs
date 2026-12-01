//! What the kit adds takes no room: records made for tests leave every element where it would be, and a dropdown in a row taller than its button closes on a press anywhere off its button and list.
use gpui::{
    Context, IntoElement, Modifiers, MouseButton, ParentElement, Render, Styled, TestAppContext,
    VisualTestContext, Window, div, hsla, point, px, size,
};
use ui_kit::probe::{Labels, Mark, Why};
use ui_kit::{Controls, Dropdown, Item, Palette, Probed};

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

/// A row 8 px in from the window, its children 4 px apart, with every kind of record on it before its one child, 20 px square.
struct Recorded;

impl Render for Recorded {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Controls::clear(cx);
        let mark = || Mark {
            why: Why::Hover,
            ring: false,
            color: hsla(0., 0., 0.9, 1.),
            ground: hsla(0., 0., 1., 1.),
            text: None,
            shadow: Vec::new(),
            border: false,
            hover: None,
            corners: [0.; 4],
            disabled: false,
        };
        let labels = || Labels {
            text: "".into(),
            label: "Row".into(),
            disabled: false,
        };
        div()
            .size_full()
            .flex()
            .gap(px(4.))
            .p(px(8.))
            .probe("row")
            .note(|| "a note".into())
            .popup(|| vec!["row".into()])
            .marked("row", mark)
            .labeled("row".into(), labels)
            .surfaced()
            .child(div().w(px(20.)).h(px(20.)).probe("square"))
    }
}

#[gpui::test]
fn records_take_no_room(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Recorded);
    cx.simulate_resize(size(px(300.), px(200.)));
    cx.run_until_parked();
    let square = cx
        .update(|_, cx| Controls::get(cx, "square"))
        .expect("drawn");
    let expected = gpui::Bounds::new(point(px(8.), px(8.)), size(px(20.), px(20.)));
    assert_eq!(square, expected, "the square is where the row puts it");
    assert!(
        cx.update(|_, cx| Controls::shows(cx, "a note")),
        "the note was recorded"
    );
}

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
