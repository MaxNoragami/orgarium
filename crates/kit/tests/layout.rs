//! What the kit adds takes no room: records made for tests leave every element where it would be.
use gpui::{
    Context, IntoElement, ParentElement, Render, Styled, TestAppContext, Window, div, hsla, point,
    px, size,
};
use ui_kit::probe::{Labels, Mark, Why};
use ui_kit::{Controls, Probed};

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
