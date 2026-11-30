//! The keyboard's marks: each shows only after a key, as a thin ring around
//! a focused button or a fill on the keyboard's item, and goes on a mouse
//! move. Every mark drawn is checked as painted (docs/rendering.org).
mod common;
use common::pick::*;
use common::{app, marks_on};
use gpui::{Modifiers, VisualTestContext, point, px};
use ui_kit::probe::Why;

/// Whether `name` shows the keyboard's mark: a ring when `ring`, else a fill.
fn keyboard_on(cx: &mut VisualTestContext, name: &str, ring: bool) -> bool {
    marks_on(cx, name)
        .iter()
        .any(|m| m.why == Why::Keyboard && m.ring == ring)
}

/// Every keyboard mark drawn in the last frame, by item.
fn keyboard_marks(cx: &mut VisualTestContext) -> Vec<String> {
    common::drawn_marks(cx)
        .into_iter()
        .filter(|(_, m)| m.why == Why::Keyboard)
        .map(|(n, _)| n.to_string())
        .collect()
}

/// Press and release `key` as the platform sends it, so the window counts
/// the keyboard as in use; a button clicks on the release.
fn press(cx: &mut VisualTestContext, key: &str) {
    let keystroke = gpui::Keystroke::parse(key).unwrap();
    cx.simulate_event(gpui::KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(gpui::KeyUpEvent { keystroke });
    cx.run_until_parked();
}

/// Move the pointer to a corner of the window, over nothing.
fn nudge_mouse(cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(point(px(890.), px(790.)), None, Modifiers::none());
    cx.run_until_parked();
}

const MEET: &str = "Meet <2026-12-01 Tue 10:00>--<2026-12-01 Tue 11:30> here\n";

#[test]
fn the_calendar_cursor_shows_after_a_key_and_goes_on_a_mouse_move() {
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, MEET);
    assert_eq!(
        keyboard_marks(cx),
        Vec::<String>::new(),
        "opened by a click"
    );
    // Days after the end are disabled for the start; the cursor's fill is not dimmed with them.
    press(cx, "right");
    assert!(keyboard_on(cx, "day-2026-12-02", false));
    assert!(!keyboard_on(cx, "day-2026-12-01", false));
    nudge_mouse(cx);
    assert_eq!(
        keyboard_marks(cx),
        Vec::<String>::new(),
        "the mouse is back"
    );
}

#[test]
fn the_calendar_header_rings_only_after_a_key_and_takes_enter() {
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, "Trip <2026-11-20 Fri> here\n");
    cx.update(|w, cx| w.focus_next(cx));
    assert!(
        !keyboard_on(cx, "calendar-prev", true),
        "focus moved, no key yet"
    );
    press(cx, "enter");
    assert!(keyboard_on(cx, "calendar-prev", true));
    assert!(
        bounds(cx, "day-2026-10-15").is_some(),
        "Enter shows October"
    );
    for name in ["calendar-month", "calendar-year", "calendar-next"] {
        cx.update(|w, cx| w.focus_next(cx));
        press(cx, "shift");
        assert!(keyboard_on(cx, name, true), "{name}");
    }
    press(cx, "space");
    assert!(
        bounds(cx, "day-2026-11-15").is_some(),
        "Space shows November"
    );
}

#[test]
fn the_clock_fills_the_field_the_keys_change_once_they_are_used() {
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, MEET);
    click(cx, "picker-time");
    let hour = marks_on(cx, "Hour");
    assert!(
        hour.len() == 1 && hour[0].why == Why::Chosen,
        "the dial sets the hour: {hour:?}"
    );
    press(cx, "right");
    assert!(keyboard_on(cx, "Minute", false));
    assert!(marks_on(cx, "Hour").is_empty());
    assert!(marks_on(cx, "Minute").iter().all(|m| !m.ring), "no ring");
}

#[test]
fn the_keyboard_row_of_a_menu_shows_after_a_key_and_the_chosen_row_keeps_its_fill() {
    let mut cx = app();
    let note = "* TODO Pack\n\nText\n";
    let (view, cx) = common::open(&mut cx, note);
    view.update(cx, |v, cx| v.set_caret(note.len(), cx));
    let chip = view
        .read_with(cx, |v, _| v.chip_point(0, 0))
        .expect("the state chip");
    cx.simulate_click(chip, Modifiers::none());
    assert_eq!(
        keyboard_marks(cx),
        Vec::<String>::new(),
        "opened by a click"
    );
    press(cx, "down");
    assert!(keyboard_on(cx, "menu-DONE", false));
    let todo = marks_on(cx, "menu-TODO");
    assert!(todo.len() == 1 && todo[0].why == Why::Chosen, "{todo:?}");
}

#[test]
fn the_keyboard_row_of_a_dropdown_shows_after_a_key() {
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, "Trip <2026-11-20 Fri> here\n");
    click(cx, "kind");
    assert_eq!(
        keyboard_marks(cx),
        Vec::<String>::new(),
        "opened by a click"
    );
    press(cx, "down");
    assert!(keyboard_on(cx, "kind-inactive", false));
    nudge_mouse(cx);
    assert!(!keyboard_on(cx, "kind-inactive", false));
}
