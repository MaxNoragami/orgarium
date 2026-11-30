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
        .filter(|(_, m)| matches!(m.why, Why::Keyboard | Why::ChosenCursor))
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
    let minute = only(cx, "Minute");
    assert!(
        minute.why == Why::ChosenCursor && !minute.ring,
        "{minute:?}"
    );
    assert!(marks_on(cx, "Hour").is_empty());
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

/// The one mark on `name`, after checking every mark drawn.
fn only(cx: &mut VisualTestContext, name: &str) -> ui_kit::probe::Mark {
    let marks = marks_on(cx, name);
    assert_eq!(marks.len(), 1, "{name}: {marks:?}");
    marks[0].clone()
}

#[test]
fn a_chosen_segment_under_the_keyboard_is_one_darker_fill_and_no_ring() {
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, "Trip <2026-11-20 Fri> here\n");
    click(cx, "picker-repeat");
    click(cx, "repeat-Off");
    press(cx, "right");
    let m = only(cx, "repeat-Day");
    assert!(m.why == Why::ChosenCursor && !m.ring, "{m:?}");
}

#[test]
fn a_dropdown_opened_from_the_keyboard_shows_the_cursor_on_its_chosen_row() {
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, "Trip <2026-11-20 Fri> here\n");
    click(cx, "picker-repeat");
    click(cx, "repeat-Off");
    // Up leaves the segments for the tabs, then the type dropdown.
    press(cx, "up");
    press(cx, "up");
    assert_eq!(only(cx, "kind").why, Why::ChosenCursor);
    press(cx, "down");
    assert_eq!(only(cx, "kind-active").why, Why::ChosenCursor);
    assert!(marks_on(cx, "kind-inactive").is_empty());
}

#[test]
fn a_picker_opened_from_its_key_shows_the_cursor_on_the_chosen_day() {
    let mut cx = app();
    let note = "* TODO Pack\nDEADLINE: <2026-12-04 Fri>\n";
    let (view, cx) = common::open(&mut cx, note);
    view.update(cx, |v, cx| v.set_caret(3, cx));
    press(cx, "alt-d");
    assert!(
        view.read_with(cx, |v, _| v.is_picking()),
        "alt-d opens the picker"
    );
    assert_eq!(only(cx, "day-2026-12-04").why, Why::ChosenCursor);
}

#[test]
fn plain_buttons_ring_and_buttons_with_a_chosen_state_fill_and_a_click_ends_both() {
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, "Trip <2026-11-20 Fri> here\n");
    click(cx, "calendar-prev");
    assert!(
        marks_on(cx, "calendar-prev").is_empty(),
        "a click shows no ring"
    );
    press(cx, "enter");
    assert!(bounds(cx, "day-2026-09-15").is_some(), "Enter pages back");
    assert!(only(cx, "calendar-prev").ring);
    click(cx, "calendar-month");
    press(cx, "enter");
    let month = only(cx, "calendar-month");
    assert!(
        matches!(month.why, Why::Keyboard | Why::ChosenCursor) && !month.ring,
        "{month:?}"
    );
    click(cx, "calendar-next");
    assert_eq!(
        keyboard_marks(cx),
        Vec::<String>::new(),
        "the click ends them"
    );
}

#[test]
fn the_dial_shows_its_value_with_the_chosen_look() {
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, MEET);
    click(cx, "picker-time");
    assert_eq!(only(cx, "dial-value").why, Why::Chosen);
}

#[test]
fn a_disabled_day_under_the_cursor_reads_and_records_the_ink_it_paints() {
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, MEET);
    // Days after the end are disabled while the start is picked.
    press(cx, "right");
    let m = only(cx, "day-2026-12-02");
    assert_eq!(m.why, Why::Keyboard);
    let fill = ui_kit::solid(m.color, m.ground);
    assert!(common::contrast(m.text.unwrap(), fill) >= 4.5, "{m:?}");
}

#[test]
fn a_suggested_time_under_the_keyboard_reads() {
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, "Trip <2026-11-20 Fri> here\n");
    click(cx, "picker-time");
    press(cx, "right");
    // marks_on checks every mark's text, the suggested minute's included.
    assert_eq!(only(cx, "Minute").why, Why::ChosenCursor);
}

/// Scroll the wheel over `name` without moving the pointer there first.
fn scroll_over(cx: &mut VisualTestContext, name: &'static str) {
    let position = center(cx, name);
    cx.simulate_event(gpui::ScrollWheelEvent {
        position,
        delta: gpui::ScrollDelta::Lines(point(0., 1.)),
        ..Default::default()
    });
    cx.run_until_parked();
}

#[test]
fn a_scroll_counts_as_the_pointer_and_hides_the_keyboard_marks_until_the_next_key() {
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, MEET);
    press(cx, "right");
    assert!(keyboard_on(cx, "day-2026-12-02", false));
    scroll_over(cx, "picker");
    assert_eq!(
        keyboard_marks(cx),
        Vec::<String>::new(),
        "the wheel is the pointer"
    );
    press(cx, "right");
    assert!(
        keyboard_on(cx, "day-2026-12-03", false),
        "a key brings them back"
    );
}

#[test]
fn tab_moves_to_the_next_view_and_the_cursor_shows_on_its_control() {
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, MEET);
    assert_eq!(
        keyboard_marks(cx),
        Vec::<String>::new(),
        "opened by a click"
    );
    press(cx, "tab");
    assert!(bounds(cx, "dial").is_some(), "Tab shows the time");
    assert_eq!(only(cx, "Hour").why, Why::ChosenCursor);
    assert_eq!(keyboard_marks(cx), vec!["Hour".to_owned()]);
    press(cx, "shift-tab");
    assert_eq!(only(cx, "day-2026-12-01").why, Why::ChosenCursor);
}
