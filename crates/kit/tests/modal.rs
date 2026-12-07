//! The modal card: what closes it, what doesn't, and Tab cycling among its stops.
mod support;
use gpui::{
    Context, Entity, FocusHandle, IntoElement, Modifiers, ParentElement, Render, Styled,
    TestAppContext, VisualTestContext, Window, div, point, px, size,
};
use support::{bounds, click, palette, press};
use ui_kit::{Button, Controls};

struct Harness {
    open: bool,
    pressed: usize,
    stops: [FocusHandle; 2],
    close: FocusHandle,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Controls::clear(cx);
        let p = palette();
        let weak = cx.weak_entity();
        let modal = self.open.then(|| {
            let button = |id: &'static str, focus: &FocusHandle| {
                Button::new(id, id, p)
                    .track_focus(focus)
                    .on_click(cx.listener(|h, _, _, _| {
                        h.pressed += 1;
                    }))
            };
            ui_kit::modal("card", "Card", p)
                .width(px(200.))
                .stops(self.stops.to_vec())
                .close_button(self.close.clone())
                .on_close(move |_, cx| _ = weak.update(cx, |h, cx| (h.open = false, cx.notify())))
                .child(button("one", &self.stops[0]))
                .child(button("two", &self.stops[1]))
        });
        div().size_full().relative().child("Page").children(modal)
    }
}

/// A new window with the modal open and its first stop focused.
fn open(cx: &mut TestAppContext) -> (Entity<Harness>, VisualTestContext) {
    cx.update(ui_kit::bind_keys);
    let (h, vcx) = cx.add_window_view(|_, cx| Harness {
        open: true,
        pressed: 0,
        stops: [cx.focus_handle(), cx.focus_handle()],
        close: cx.focus_handle(),
    });
    vcx.simulate_resize(size(px(500.), px(400.)));
    vcx.update(|window, cx| window.focus(&h.read(cx).stops[0].clone(), cx));
    vcx.run_until_parked();
    (h, vcx.clone())
}

#[gpui::test]
fn presses_inside_the_card_keep_it_open(cx: &mut TestAppContext) {
    let (h, mut cx) = open(cx);
    click(&mut cx, "one");
    assert_eq!(h.read_with(&cx, |h, _| h.pressed), 1, "its buttons work");
    let card = bounds(&mut cx, "card").unwrap();
    cx.simulate_click(
        point(card.left() + px(4.), card.bottom() - px(4.)),
        Modifiers::none(),
    );
    assert!(
        h.read_with(&cx, |h, _| h.open),
        "a press on its padding keeps it"
    );
}

#[gpui::test]
fn escape_a_press_outside_or_the_corner_button_closes_it(cx: &mut TestAppContext) {
    type Close = fn(&mut VisualTestContext);
    let ways: [(&str, Close); 3] = [
        ("escape", |cx| press(cx, "escape")),
        ("outside", |cx| {
            cx.simulate_click(point(px(10.), px(10.)), Modifiers::none());
            cx.run_until_parked();
        }),
        ("corner", |cx| click(cx, "card-close")),
    ];
    for (way, close) in ways {
        let (h, mut vcx) = open(cx);
        close(&mut vcx);
        assert!(!h.read_with(&vcx, |h, _| h.open), "{way}");
    }
}

#[gpui::test]
fn the_corner_button_sits_at_the_top_right(cx: &mut TestAppContext) {
    let (_, mut cx) = open(cx);
    let (card, close) = (
        bounds(&mut cx, "card").unwrap(),
        bounds(&mut cx, "card-close").unwrap(),
    );
    assert!(card.contains(&close.origin) && close.left() > card.center().x);
    assert!(close.top() < card.center().y);
}

#[gpui::test]
fn tab_cycles_among_the_stops(cx: &mut TestAppContext) {
    let (h, mut cx) = open(cx);
    let mut focused = |keys: &str| {
        press(&mut cx, keys);
        let stops = h.read_with(&cx, |h, _| h.stops.clone());
        cx.update(|window, _| stops.iter().position(|s| s.is_focused(window)))
    };
    assert_eq!(focused("tab"), Some(1));
    assert_eq!(focused("tab"), Some(0), "wraps");
    assert_eq!(focused("shift-tab"), Some(1));
}
