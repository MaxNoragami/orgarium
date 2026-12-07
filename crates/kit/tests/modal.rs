//! The modal card: closing by Escape and by a press outside, and Tab cycling among its stops.
use gpui::{
    Context, FocusHandle, IntoElement, Modifiers, ParentElement, Render, Styled, TestAppContext,
    VisualTestContext, Window, div, hsla, point, px, size,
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
        let modal = self.open.then(|| {
            let button = |id: &'static str, focus: &FocusHandle| {
                Button::new(id, id, p)
                    .track_focus(focus)
                    .on_click(cx.listener(|h, _, _, cx| {
                        h.pressed += 1;
                        cx.notify();
                    }))
            };
            ui_kit::modal("card", "Card", p)
                .width(px(200.))
                .stops(self.stops.to_vec())
                .close_button(self.close.clone())
                .on_close({
                    let weak = cx.weak_entity();
                    move |_, cx| {
                        _ = weak.update(cx, |h, cx| {
                            h.open = false;
                            cx.notify();
                        });
                    }
                })
                .child(button("one", &self.stops[0]))
                .child(button("two", &self.stops[1]))
        });
        div().size_full().relative().child("Page").children(modal)
    }
}

fn open(cx: &mut TestAppContext) -> (gpui::Entity<Harness>, &mut VisualTestContext) {
    cx.update(ui_kit::bind_keys);
    let (h, vcx) = cx.add_window_view(|_, cx| Harness {
        open: true,
        pressed: 0,
        stops: [cx.focus_handle(), cx.focus_handle()],
        close: cx.focus_handle(),
    });
    vcx.simulate_resize(size(px(500.), px(400.)));
    vcx.update(|window, cx| {
        let first = h.read(cx).stops[0].clone();
        window.focus(&first, cx);
    });
    vcx.run_until_parked();
    (h, vcx)
}

fn is_open(h: &gpui::Entity<Harness>, cx: &mut VisualTestContext) -> bool {
    h.read_with(cx, |h, _| h.open)
}

fn click_at(cx: &mut VisualTestContext, at: gpui::Point<gpui::Pixels>) {
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn a_press_inside_the_card_keeps_it_open_and_one_outside_closes_it(cx: &mut TestAppContext) {
    let (h, cx) = open(cx);
    let one = cx.update(|_, cx| Controls::get(cx, "one")).unwrap();
    click_at(cx, one.center());
    assert_eq!(h.read_with(cx, |h, _| h.pressed), 1, "the button works");
    let card = cx.update(|_, cx| Controls::get(cx, "card")).unwrap();
    click_at(cx, point(card.right() - px(4.), card.bottom() - px(4.)));
    assert!(is_open(&h, cx), "a press on the card's padding keeps it");
    click_at(cx, point(px(10.), px(10.)));
    assert!(!is_open(&h, cx), "a press outside closes it");
}

#[gpui::test]
fn escape_closes_it(cx: &mut TestAppContext) {
    let (h, cx) = open(cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!is_open(&h, cx));
}

#[gpui::test]
fn tab_cycles_among_the_stops(cx: &mut TestAppContext) {
    let (h, cx) = open(cx);
    let focused = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            let stops = h.read(cx).stops.clone();
            stops.iter().position(|s| s.is_focused(window))
        })
    };
    assert_eq!(focused(cx), Some(0));
    cx.simulate_keystrokes("tab");
    assert_eq!(focused(cx), Some(1));
    cx.simulate_keystrokes("tab");
    assert_eq!(focused(cx), Some(0), "wraps");
    cx.simulate_keystrokes("shift-tab");
    assert_eq!(focused(cx), Some(1));
}

#[gpui::test]
fn the_corner_button_closes_it(cx: &mut TestAppContext) {
    let (h, cx) = open(cx);
    let card = cx.update(|_, cx| Controls::get(cx, "card")).unwrap();
    let close = cx.update(|_, cx| Controls::get(cx, "card-close")).unwrap();
    assert!(
        close.right() <= card.right() && close.top() >= card.top(),
        "inside the card"
    );
    assert!(close.left() > card.center().x, "on its right");
    click_at(cx, close.center());
    assert!(!is_open(&h, cx));
}
