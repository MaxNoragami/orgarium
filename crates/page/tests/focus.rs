//! Keyboard focus and picked marks in the controls: each ring and mark is
//! drawn, and has 3:1 against what it sits on (docs/rendering.org).
mod common;
use common::pick::*;
use common::{app, contrast, drawn_marks};
use gpui::{Modifiers, VisualTestContext};

/// The control `name` draws a ring, at 3:1 on its ground.
fn rings(cx: &mut VisualTestContext, name: &str) {
    let (rings, _) = drawn_marks(cx);
    let (ring, ground) = rings
        .get(name)
        .unwrap_or_else(|| panic!("{name} draws no ring; rings: {:?}", rings.keys()));
    let c = contrast(*ring, *ground);
    assert!(c >= 3., "{name}'s ring: {c:.2}");
}

fn no_ring(cx: &mut VisualTestContext, name: &str) {
    let (rings, _) = drawn_marks(cx);
    assert!(!rings.contains_key(name), "{name} draws a ring");
}

const MEET: &str = "Meet <2026-12-01 Tue 10:00>--<2026-12-01 Tue 11:30> here\n";

#[test]
fn the_calendar_cursor_rings_its_day_even_a_disabled_one() {
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, MEET);
    rings(cx, "day-2026-12-01");
    // Days after the end are disabled for the start; the ring is not dimmed with them.
    cx.simulate_keystrokes("right");
    rings(cx, "day-2026-12-02");
    no_ring(cx, "day-2026-12-01");
}

/// Press and release `key`: a button clicks on the release.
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

#[test]
fn the_calendar_header_takes_focus_shows_a_ring_and_takes_enter() {
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, "Trip <2026-11-20 Fri> here\n");
    cx.update(|w, cx| w.focus_next(cx));
    press(cx, "enter");
    rings(cx, "calendar-prev");
    assert!(
        bounds(cx, "day-2026-10-15").is_some(),
        "Enter shows October"
    );
    for name in ["calendar-month", "calendar-year", "calendar-next"] {
        cx.update(|w, cx| w.focus_next(cx));
        press(cx, "shift");
        rings(cx, name);
    }
    press(cx, "space");
    assert!(
        bounds(cx, "day-2026-11-15").is_some(),
        "Space shows November"
    );
}

#[test]
fn the_clock_rings_the_field_the_keys_change() {
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, MEET);
    click(cx, "picker-time");
    rings(cx, "Hour");
    cx.simulate_keystrokes("right");
    rings(cx, "Minute");
    no_ring(cx, "Hour");
}

#[test]
fn the_keyboard_row_of_a_menu_rings_and_the_chosen_row_alone_does_not() {
    let mut cx = app();
    let note = "* TODO Pack\n\nText\n";
    let (view, cx) = common::open(&mut cx, note);
    view.update(cx, |v, cx| v.set_caret(note.len(), cx));
    let chip = view
        .read_with(cx, |v, _| v.chip_point(0, 0))
        .expect("the state chip");
    cx.simulate_click(chip, Modifiers::none());
    rings(cx, "menu-TODO");
    cx.simulate_keystrokes("down");
    rings(cx, "menu-DONE");
    no_ring(cx, "menu-TODO");
}

#[test]
fn the_keyboard_row_of_a_dropdown_rings() {
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, "Trip <2026-11-20 Fri> here\n");
    click(cx, "kind");
    rings(cx, "kind-active");
    cx.simulate_keystrokes("down");
    rings(cx, "kind-inactive");
    no_ring(cx, "kind-active");
}

#[test]
fn a_picked_day_has_a_mark_that_range_days_and_today_lack() {
    let today = chrono::Local::now().date_naive();
    let (a, b) = (today + chrono::Days::new(1), today + chrono::Days::new(4));
    let f = |d: chrono::NaiveDate| d.format("%Y-%m-%d %a").to_string();
    let org = format!("Trip <{}>--<{}> here\n", f(a), f(b));
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, &org);
    // Focus elsewhere: the mark does not depend on the calendar's focus.
    cx.update(|w, cx| w.focus_next(cx));
    let (_, marks) = drawn_marks(cx);
    for day in [a, b] {
        let name = format!("day-{day}");
        let (mark, ground) = marks
            .get(name.as_str())
            .unwrap_or_else(|| panic!("{name} has no mark: {:?}", marks.keys()));
        let c = contrast(*mark, *ground);
        assert!(c >= 3., "{name}'s mark: {c:.2}");
    }
    for day in [today, a + chrono::Days::new(1)] {
        let name = format!("day-{day}");
        assert!(
            !marks.contains_key(name.as_str()),
            "{name} is marked as picked"
        );
    }
}
