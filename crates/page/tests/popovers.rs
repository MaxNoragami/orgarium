//! What floats over the page, as painted: every popover, menu, list, link field, and tooltip sits on the paper with a quiet 1 px edge, the shared radius, and the one soft shadow; and the type list closes on a press outside it and toggles on its own button.
mod common;
use common::pick::{bounds, click, open_on, org, picking};
use common::{app, open};
use gpui::{Bounds, Modifiers, MouseButton, Pixels, VisualTestContext, point, px};
use note_page::{NoteRef, style};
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

/// Check every surface painted in the last frame: the paper, a 1 px edge in the quiet color all round, the shared shadow, and a 6 px radius. The date picker's card is set to 8 px after `ui_kit::raised` records it, so its radius is not checked here.
fn check_all(cx: &mut VisualTestContext, what: &str) -> Vec<Surface> {
    let all = surfaces(cx);
    let p = style::palette();
    let card = bounds(cx, "picker");
    for s in &all {
        assert_eq!(s.widths, [1.; 4], "{what}: a 1 px edge all round");
        assert_eq!(s.edge, Some(p.edge), "{what}: the edge in the quiet color");
        assert_eq!(s.fill, Some(p.paper), "{what}: on the paper");
        assert_eq!(s.shadow, ui_kit::lift(&p), "{what}: the one soft shadow");
        if card != Some(s.bounds) {
            assert_eq!(s.corners, [6.; 4], "{what}: the shared radius");
        }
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
fn the_link_bar_field_and_completion_sit_on_the_raised_surface() {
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
    raised_around(cx, "link-field");
    cx.simulate_keystrokes("escape");
    common::put_caret(&view, cx, org.find("New ").unwrap() + 4);
    cx.simulate_input("[[Oth");
    raised_around(cx, "completion");
}

#[test]
fn the_type_list_closes_on_a_press_outside_and_toggles_on_its_button() {
    let note = "* Report\nDEADLINE: <2026-11-28 Sat>\n";
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, note);
    let listed = |cx: &mut VisualTestContext| bounds(cx, "kind-scheduled").is_some();
    click(cx, "kind");
    assert!(listed(cx), "the button opens the list");
    click(cx, "kind");
    assert!(
        !listed(cx),
        "a press on its button closes it, and the click does not reopen it"
    );
    assert!(picking(&view, cx));
    click(cx, "kind");
    assert!(listed(cx), "and opens it again");
    let card = bounds(cx, "picker").unwrap();
    let list = bounds(cx, "kind-scheduled").unwrap();
    let outside = point(card.left() + px(4.), card.top() + px(4.));
    assert!(!list.contains(&outside) && !bounds(cx, "kind").unwrap().contains(&outside));
    cx.simulate_click(outside, Modifiers::none());
    cx.run_until_parked();
    assert!(!listed(cx), "a press outside the list closes it");
    assert!(picking(&view, cx), "and leaves the picker open");
    assert_eq!(org(&view, cx), note);
}
