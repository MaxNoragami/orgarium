//! Buttons, segmented controls and dropdowns, by mouse and by keys.
use gpui::{
    Context, InteractiveElement, IntoElement, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers,
    ParentElement, Render, Styled, TestAppContext, VisualTestContext, Window, div, hsla, px, size,
};
use ui_kit::{Button, Controls, Dropdown, Item, Palette, Segmented};

fn palette() -> Palette {
    let grey = hsla(0., 0., 0.5, 1.);
    Palette {
        ink: hsla(0., 0., 0.1, 1.),
        muted: grey,
        faint: grey,
        accent: hsla(0.05, 0.6, 0.4, 1.),
        paper: hsla(0., 0., 1., 1.),
        edge: hsla(0., 0., 1., 1.),
        ring: hsla(0.05, 0.6, 0.4, 1.),
        on_accent: hsla(0., 0., 1., 1.),
        hover: hsla(0., 0., 0.94, 1.),
        range: grey,
        chosen: (hsla(0.05, 0.55, 0.32, 1.), hsla(0.05, 0.6, 0.93, 1.)),
        font: "Noto Sans",
    }
}

gpui::actions!(harness, [Submit]);

#[derive(Default)]
struct Harness {
    kind: usize,
    view: usize,
    pressed: usize,
    submitted: usize,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Controls::clear(cx);
        let p = palette();
        let mut list = Dropdown::new("kind", "Type", p).current(self.kind);
        for name in ["a", "b", "c"] {
            list = list.item(Item {
                id: format!("kind-{name}").into(),
                label: name.into(),
                about: Some(format!("About {name}").into()),
                tint: None,
            });
        }
        let list = list.on_pick(cx.listener(|h, n: &usize, _, cx| {
            h.kind = *n;
            cx.notify();
        }));
        let mut tabs = Segmented::new("views", "View", p).tabs();
        for (n, name) in ["one", "two", "three"].into_iter().enumerate() {
            tabs = tabs.item(
                Button::new(name, name, p)
                    .on(self.view == n)
                    .on_click(cx.listener(move |h, _, _, cx| {
                        h.view = n;
                        cx.notify();
                    })),
            );
        }
        let press = Button::new("done", "Done", p)
            .primary()
            .on_click(cx.listener(|h, _, _, cx| {
                h.pressed += 1;
                cx.notify();
            }));
        div()
            .key_context("Outer")
            .on_action(cx.listener(|h, _: &Submit, _, _| h.submitted += 1))
            .size_full()
            .p_4()
            .flex()
            .flex_col()
            .gap_4()
            .child(list)
            .child(div().w(px(300.)).flex().child(tabs))
            .child(div().flex().child(press))
    }
}

fn open(cx: &mut TestAppContext) -> (gpui::Entity<Harness>, &mut VisualTestContext) {
    cx.update(|cx| {
        ui_kit::bind_keys(cx);
        cx.bind_keys([gpui::KeyBinding::new("enter", Submit, Some("Outer"))]);
    });
    let (h, vcx) = cx.add_window_view(|_, _| Harness::default());
    vcx.simulate_resize(size(px(500.), px(400.)));
    vcx.run_until_parked();
    (h, vcx)
}

fn click(cx: &mut VisualTestContext, name: &str) {
    cx.run_until_parked();
    let b = cx
        .update(|_, cx| Controls::get(cx, name))
        .unwrap_or_else(|| panic!("{name} is not drawn"));
    cx.simulate_click(b.center(), Modifiers::none());
    cx.run_until_parked();
}

fn drawn(cx: &mut VisualTestContext, name: &str) -> bool {
    cx.run_until_parked();
    cx.update(|_, cx| Controls::get(cx, name)).is_some()
}

#[gpui::test]
fn a_dropdown_opens_a_popover_and_picks_by_mouse(cx: &mut TestAppContext) {
    let (h, cx) = open(cx);
    assert!(!drawn(cx, "kind-b"), "closed at first");
    click(cx, "kind");
    let button = cx.update(|_, cx| Controls::get(cx, "kind")).unwrap();
    let item = cx.update(|_, cx| Controls::get(cx, "kind-b")).unwrap();
    assert!(item.top() >= button.bottom(), "the list opens under it");
    click(cx, "kind-b");
    assert_eq!(h.read_with(cx, |h, _| h.kind), 1);
    assert!(!drawn(cx, "kind-b"), "picking closes it");
}

/// Rest the pointer on control `name` long enough for its tooltip.
fn rest_on(cx: &mut VisualTestContext, name: &str) {
    cx.run_until_parked();
    let b = cx.update(|_, cx| Controls::get(cx, name)).unwrap();
    cx.simulate_mouse_move(b.center(), None, Modifiers::none());
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    cx.run_until_parked();
}

fn tip_shown(cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| Controls::shows(cx, "tooltip"))
}

#[gpui::test]
fn a_tooltip_hides_while_its_dropdown_is_open(cx: &mut TestAppContext) {
    let (_, cx) = open(cx);
    rest_on(cx, "kind");
    assert!(tip_shown(cx), "resting on the button shows its tooltip");
    assert!(!drawn(cx, "tooltip"), "a tooltip is no control to hit");
    click(cx, "kind");
    cx.simulate_keystrokes("escape");
    rest_on(cx, "kind");
    assert!(tip_shown(cx), "closed again, the tooltip is back");
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert!(drawn(cx, "kind-a"), "Down opened the list");
    assert!(!tip_shown(cx), "the tooltip went at once");
    rest_on(cx, "kind");
    assert!(!tip_shown(cx), "and stays away while the list is open");
}

#[gpui::test]
fn a_dropdown_works_by_keys(cx: &mut TestAppContext) {
    let (h, cx) = open(cx);
    click(cx, "kind");
    cx.simulate_keystrokes("down down enter");
    assert_eq!(h.read_with(cx, |h, _| h.kind), 2);
    assert!(!drawn(cx, "kind-a"));
    cx.simulate_keystrokes("down");
    assert!(drawn(cx, "kind-a"), "Down on the button opens it");
    cx.simulate_keystrokes("escape");
    assert!(!drawn(cx, "kind-a"), "Escape closes it");
    assert_eq!(h.read_with(cx, |h, _| h.kind), 2, "and picks nothing");
}

#[gpui::test]
fn segments_pick_by_click_and_arrows(cx: &mut TestAppContext) {
    let (h, cx) = open(cx);
    click(cx, "two");
    assert_eq!(h.read_with(cx, |h, _| h.view), 1);
    cx.simulate_keystrokes("right");
    assert_eq!(h.read_with(cx, |h, _| h.view), 2);
    cx.simulate_keystrokes("left left left");
    assert_eq!(h.read_with(cx, |h, _| h.view), 0, "stops at the first");
}

#[gpui::test]
fn buttons_take_enter_and_are_big_enough(cx: &mut TestAppContext) {
    let (h, cx) = open(cx);
    click(cx, "done");
    for key in ["enter", "space"] {
        let keystroke = Keystroke::parse(key).unwrap();
        cx.simulate_event(KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        cx.simulate_event(KeyUpEvent { keystroke });
    }
    assert_eq!(h.read_with(cx, |h, _| h.pressed), 3);
    assert_eq!(
        h.read_with(cx, |h, _| h.submitted),
        0,
        "Enter on a button is the button's, not the view's around it"
    );
    for name in ["kind", "one", "two", "three", "done"] {
        let b = cx.update(|_, cx| Controls::get(cx, name)).unwrap();
        assert!(b.size.height >= px(24.), "{name}: {b:?}");
        assert!(b.size.width >= px(24.), "{name}: {b:?}");
    }
}

#[gpui::test]
fn buttons_record_the_text_they_show(cx: &mut TestAppContext) {
    let (_, cx) = open(cx);
    cx.run_until_parked();
    let texts = cx.update(|_, cx| cx.global::<Controls>().texts.clone());
    assert_eq!(texts.get("done").map(|t| t.as_ref()), Some("Done"));
    assert_eq!(
        texts.get("kind").map(|t| t.as_ref()),
        Some("a"),
        "a dropdown shows its choice, and its chevron as an icon"
    );
}
