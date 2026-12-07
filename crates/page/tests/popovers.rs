//! What floats over the page, as painted: every popover, menu, list, and tooltip sits on the paper with a quiet 1 px edge, the shared radius, and the one soft shadow; and the type list closes on a press outside it and toggles on its own button.
mod common;
use common::pick::{bounds, click, open_on, org, picking};
use common::{app, open};
use gpui::{Bounds, Modifiers, MouseButton, Pixels, VisualTestContext, point, px};
use note_page::NoteRef;
use ui_kit::probe::Surface;

fn surfaces(cx: &mut VisualTestContext) -> Vec<Surface> {
    cx.run_until_parked();
    cx.update(|_, cx| {
        cx.try_global::<ui_kit::Controls>()
            .map(|c| c.surfaces.clone())
            .unwrap_or_default()
    })
}

fn holds(outer: Bounds<Pixels>, inner: Bounds<Pixels>) -> bool {
    let near = px(0.5);
    inner.left() >= outer.left() - near
        && inner.top() >= outer.top() - near
        && inner.right() <= outer.right() + near
        && inner.bottom() <= outer.bottom() + near
}

const PAPER: u32 = 0xfdfcfa;
const EDGE: u32 = 0xe3dfd7;
const INK: u32 = 0x1d1c1a;

fn soft_shadow() -> Vec<gpui::BoxShadow> {
    let shade = |a: f32, y: f32, blur: f32, spread: f32| gpui::BoxShadow {
        color: gpui::Hsla::from(gpui::rgb(INK)).opacity(a),
        offset: point(px(0.), px(y)),
        blur_radius: px(blur),
        spread_radius: px(spread),
        inset: false,
    };
    vec![shade(0.05, 1., 2., 0.), shade(0.07, 4., 10., -2.)]
}

/// Check every surface painted in the last frame: the paper, a 1 px edge in the quiet color all round, the one soft shadow, and a 6 px radius, or 8 px for the date picker's card.
fn check_all(cx: &mut VisualTestContext, what: &str) -> Vec<Surface> {
    let all = surfaces(cx);
    let card = bounds(cx, "picker");
    for s in &all {
        assert_eq!(s.widths, [1.; 4], "{what}: a 1 px edge all round");
        let (edge, paper) = (gpui::rgb(EDGE).into(), gpui::rgb(PAPER).into());
        assert_eq!(s.edge, Some(edge), "{what}: the edge in the quiet color");
        assert_eq!(s.fill, Some(paper), "{what}: on the paper");
        assert_eq!(s.shadow, soft_shadow(), "{what}: the one soft shadow");
        let radius = if card == Some(s.bounds) { 8. } else { 6. };
        assert_eq!(s.corners, [radius; 4], "{what}: the radius");
    }
    all
}

/// The raised surface painted around the control named `name`, after checking every surface painted.
fn raised_around(cx: &mut VisualTestContext, name: &str) -> Surface {
    let all = check_all(cx, name);
    let inside = bounds(cx, name).unwrap_or_else(|| panic!("{name} is drawn"));
    all.into_iter()
        .find(|s| holds(s.bounds, inside))
        .unwrap_or_else(|| panic!("{name} sits on no raised surface"))
}

fn right_press(cx: &mut VisualTestContext, p: gpui::Point<Pixels>) {
    cx.simulate_mouse_down(p, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(p, MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
}

#[test]
fn menus_sit_on_the_raised_surface() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "* TODO Pack\n\nSome text.\n");
    assert!(surfaces(cx).is_empty(), "nothing floats at rest");
    cx.simulate_keystrokes("end");
    let p = view.read_with(cx, |v, _| v.row_point(0, px(12.)).unwrap());
    cx.simulate_click(p, Modifiers::none());
    raised_around(cx, "menu-TODO");
    cx.simulate_keystrokes("escape");
    let text = view.read_with(cx, |v, _| v.point_of(14).unwrap());
    right_press(cx, text);
    assert!(view.read_with(cx, |v, _| v.context_commands()).is_some());
    raised_around(cx, "menu-Copy");
}

#[test]
fn the_picker_its_type_list_and_a_tooltip_sit_on_the_raised_surface() {
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, "* Report\nDEADLINE: <2026-11-28 Sat>\n");
    raised_around(cx, "picker");
    assert_eq!(surfaces(cx).len(), 1, "the card alone");
    let done = bounds(cx, "date-done").unwrap();
    cx.simulate_mouse_move(done.center(), None, Modifiers::none());
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    cx.run_until_parked();
    assert!(cx.update(|_, cx| ui_kit::Controls::shows(cx, "tooltip")));
    let all = check_all(cx, "a tooltip");
    assert_eq!(all.len(), 2, "the card and the tooltip");
    click(cx, "kind");
    raised_around(cx, "kind-scheduled");
}

#[test]
fn the_link_bar_and_completion_sit_on_the_raised_surface() {
    let org = "Go [[id:x][to x]] now.\n\nNew \n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    let note = NoteRef {
        title: "Other".into(),
        target: "id:o".into(),
        detail: "other".into(),
    };
    view.update(cx, |v, cx| v.set_notes(vec![note], cx));
    common::put_caret(&view, cx, org.find("to x").unwrap() + 1);
    raised_around(cx, "link-bar");
    cx.simulate_keystrokes("ctrl-k");
    cx.simulate_input("Oth");
    raised_around(cx, "completion");
    cx.simulate_keystrokes("escape");
    common::put_caret(&view, cx, view.read_with(cx, |v, _| v.text().len() - 1));
    cx.simulate_input("[[Oth");
    raised_around(cx, "completion");
}

/// Press at `at`, and say whether the type list shows after the press and after the release.
fn press(cx: &mut VisualTestContext, at: gpui::Point<Pixels>) -> (bool, bool) {
    let listed = |cx: &mut VisualTestContext| bounds(cx, "kind-scheduled").is_some();
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    let down = listed(cx);
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    (down, listed(cx))
}

#[test]
fn the_type_list_closes_on_a_press_outside_and_toggles_on_its_button() {
    let note = "* Report\nDEADLINE: <2026-11-28 Sat>\n";
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, note);
    let kind = bounds(cx, "kind").unwrap().center();
    assert_eq!(
        press(cx, kind),
        (false, true),
        "the button opens the list on its click"
    );
    assert_eq!(
        press(cx, kind),
        (true, false),
        "a press on its button leaves the list, and its click closes it"
    );
    assert!(picking(&view, cx));
    assert_eq!(press(cx, kind), (false, true), "and opens it again");
    let card = bounds(cx, "picker").unwrap();
    let list = bounds(cx, "kind-scheduled").unwrap();
    let outside = point(card.left() + px(4.), card.top() + px(4.));
    assert!(!list.contains(&outside) && !bounds(cx, "kind").unwrap().contains(&outside));
    assert_eq!(
        press(cx, outside),
        (false, false),
        "a press outside the list closes it on the press"
    );
    assert!(picking(&view, cx), "and leaves the picker open");
    assert_eq!(org(&view, cx), note);
}

#[test]
fn scrolling_over_a_popover_still_scrolls_the_page() {
    let note = format!("* TODO Pack\n\n{}", "Line of text.\n\n".repeat(60));
    let mut cx = app();
    let (view, cx) = open(&mut cx, &note);
    let text = view.read_with(cx, |v, _| v.point_of(18).unwrap());
    right_press(cx, text);
    let menu = bounds(cx, "menu").expect("the context menu is drawn");
    let over = menu.center();
    let before = view.read_with(cx, |v, _| v.scrolled());
    cx.simulate_mouse_move(over, None, Modifiers::none());
    cx.simulate_event(gpui::ScrollWheelEvent {
        position: over,
        delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-240.))),
        ..Default::default()
    });
    cx.run_until_parked();
    assert!(
        view.read_with(cx, |v, _| v.scrolled()) > before,
        "wheel over a popover scrolls the page beneath it"
    );
}
