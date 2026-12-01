//! Grabbing an end of a range in the calendar: a press on the start or the
//! end day holds that end, the band follows it, and the other end stays.
//! A click moves the nearer end; the keys keep their own end.
mod common;
use chrono::NaiveDate;
use common::app;
use common::mark_problems;
use common::pick::*;
use gpui::{CursorStyle, Modifiers, MouseButton, VisualTestContext};
use note_page::TextPage;

fn day(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

fn now(view: &gpui::Entity<TextPage>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |v, _| v.picking()).unwrap()
}

fn band(
    view: &gpui::Entity<TextPage>,
    cx: &mut VisualTestContext,
) -> Option<(NaiveDate, NaiveDate)> {
    cx.run_until_parked();
    view.read_with(cx, |v, _| v.picker_days()).unwrap().1
}

fn press(cx: &mut VisualTestContext, name: &'static str) {
    let p = center(cx, name);
    cx.simulate_mouse_down(p, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

fn over(cx: &mut VisualTestContext, name: &'static str) {
    let p = center(cx, name);
    cx.simulate_mouse_move(p, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

fn let_go(cx: &mut VisualTestContext, name: &'static str) {
    let p = center(cx, name);
    cx.simulate_mouse_up(p, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

const TRIP: &str = "Trip <2026-11-20 Fri>--<2026-11-25 Wed> here\n";
const MEET: &str = "Meet <2026-11-20 Fri 10:00>--<2026-11-25 Wed 11:30> here\n";

#[test]
fn grabbing_the_end_moves_only_the_end_and_the_band_follows() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, TRIP);
    press(cx, "day-2026-11-25");
    over(cx, "day-2026-11-27");
    assert_eq!(
        band(&view, cx),
        Some((day(11, 20), day(11, 27))),
        "the band follows"
    );
    assert!(mark_problems(cx).is_empty(), "{:#?}", mark_problems(cx));
    over(cx, "day-2026-11-23");
    assert_eq!(
        band(&view, cx),
        Some((day(11, 20), day(11, 23))),
        "and comes back"
    );
    assert_eq!(
        now(&view, cx),
        "<2026-11-20 Fri>--<2026-11-25 Wed>",
        "nothing before the release"
    );
    let_go(cx, "day-2026-11-23");
    assert_eq!(now(&view, cx), "<2026-11-20 Fri>--<2026-11-23 Mon>");
    click(cx, "date-done");
    assert_eq!(
        org(&view, cx),
        "Trip <2026-11-20 Fri>--<2026-11-23 Mon> here\n"
    );
}

#[test]
fn grabbing_the_start_moves_only_the_start_with_its_time() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, MEET);
    press(cx, "day-2026-11-20");
    over(cx, "day-2026-11-17");
    assert_eq!(band(&view, cx), Some((day(11, 17), day(11, 25))));
    let_go(cx, "day-2026-11-17");
    assert_eq!(
        now(&view, cx),
        "<2026-11-17 Tue 10:00>--<2026-11-25 Wed 11:30>"
    );
}

#[test]
fn an_end_dragged_past_the_other_swaps_and_each_end_keeps_its_time() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, MEET);
    press(cx, "day-2026-11-25");
    over(cx, "day-2026-11-18");
    assert_eq!(
        band(&view, cx),
        Some((day(11, 18), day(11, 20))),
        "the band flips"
    );
    let_go(cx, "day-2026-11-18");
    assert_eq!(
        now(&view, cx),
        "<2026-11-18 Wed 10:00>--<2026-11-20 Fri 11:30>"
    );
    press(cx, "day-2026-11-18");
    over(cx, "day-2026-11-26");
    let_go(cx, "day-2026-11-26");
    assert_eq!(
        now(&view, cx),
        "<2026-11-20 Fri 10:00>--<2026-11-26 Thu 11:30>"
    );
}

#[test]
fn a_drop_on_a_day_the_end_cannot_take_leaves_the_range() {
    let mut cx = app();
    let late = "Shift <2026-11-20 Fri 12:00>--<2026-11-25 Wed 09:00> here\n";
    let (view, cx) = open_on(&mut cx, late);
    press(cx, "day-2026-11-25");
    over(cx, "day-2026-11-20");
    assert_eq!(
        band(&view, cx),
        Some((day(11, 20), day(11, 25))),
        "the range stays"
    );
    let_go(cx, "day-2026-11-20");
    assert_eq!(
        now(&view, cx),
        "<2026-11-20 Fri 12:00>--<2026-11-25 Wed 09:00>",
        "09:00 is before 12:00"
    );
    // The same day with times in order takes it.
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, MEET);
    press(cx, "day-2026-11-25");
    over(cx, "day-2026-11-20");
    let_go(cx, "day-2026-11-20");
    assert_eq!(
        now(&view, cx),
        "<2026-11-20 Fri 10:00>--<2026-11-20 Fri 11:30>"
    );
}

/// The pointer's shape the calendar set with the pointer over `name`.
fn hand(cx: &mut VisualTestContext, name: &'static str) -> Option<CursorStyle> {
    let p = center(cx, name);
    cx.simulate_mouse_move(p, None, Modifiers::none());
    cursor_on(cx, "calendar-days")
}

#[test]
fn the_pointer_is_an_open_hand_over_an_end_and_closed_while_holding_one() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, TRIP);
    assert_eq!(hand(cx, "day-2026-11-20"), Some(CursorStyle::OpenHand));
    assert_eq!(hand(cx, "day-2026-11-22"), Some(CursorStyle::PointingHand));
    assert_eq!(hand(cx, "day-2026-11-25"), Some(CursorStyle::OpenHand));
    assert!(mark_problems(cx).is_empty(), "{:#?}", mark_problems(cx));
    press(cx, "day-2026-11-25");
    over(cx, "day-2026-11-10");
    assert_eq!(
        cursor_on(cx, "calendar-days"),
        Some(CursorStyle::ClosedHand),
        "holding"
    );
    over(cx, "date-done");
    assert_eq!(
        cursor_on(cx, "calendar-days"),
        Some(CursorStyle::ClosedHand),
        "off the days"
    );
    let_go(cx, "day-2026-11-25");
    assert_eq!(
        hand(cx, "day-2026-11-25"),
        Some(CursorStyle::OpenHand),
        "let go"
    );
    assert_eq!(
        now(&view, cx),
        "<2026-11-20 Fri>--<2026-11-25 Wed>",
        "back in place"
    );
    // A lone day has no ends to grab.
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, "Trip <2026-11-20 Fri> here\n");
    assert_eq!(hand(cx, "day-2026-11-20"), Some(CursorStyle::PointingHand));
}

#[test]
fn a_click_moves_the_nearer_end_and_the_keys_go_on_with_it() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, TRIP);
    click(cx, "day-2026-11-27");
    assert_eq!(
        now(&view, cx),
        "<2026-11-20 Fri>--<2026-11-27 Fri>",
        "after the end"
    );
    click(cx, "day-2026-11-18");
    assert_eq!(
        now(&view, cx),
        "<2026-11-18 Wed>--<2026-11-27 Fri>",
        "before the start"
    );
    click(cx, "day-2026-11-21");
    assert_eq!(
        now(&view, cx),
        "<2026-11-21 Sat>--<2026-11-27 Fri>",
        "nearer the start"
    );
    click(cx, "day-2026-11-24");
    assert_eq!(
        now(&view, cx),
        "<2026-11-21 Sat>--<2026-11-24 Tue>",
        "as near: the end"
    );
    cx.simulate_keystrokes("right enter");
    assert_eq!(
        org(&view, cx),
        "Trip <2026-11-21 Sat>--<2026-11-25 Wed> here\n"
    );
}

#[test]
fn the_ends_rows_choose_the_end_the_keys_move() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, TRIP);
    click(cx, "edit-end");
    cx.simulate_keystrokes("right");
    click(cx, "edit-start");
    cx.simulate_keystrokes("left enter");
    assert_eq!(
        org(&view, cx),
        "Trip <2026-11-19 Thu>--<2026-11-25 Wed> here\n"
    );
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, TRIP);
    click(cx, "edit-end");
    cx.simulate_keystrokes("left left left left enter");
    assert_eq!(
        org(&view, cx),
        "Trip <2026-11-20 Fri>--<2026-11-21 Sat> here\n",
        "the end, not the nearer start"
    );
}

#[test]
fn an_end_drops_on_the_next_months_days_and_page_down_turns_the_month_while_holding() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, TRIP);
    press(cx, "day-2026-11-25");
    over(cx, "day-2026-12-03");
    assert_eq!(band(&view, cx), Some((day(11, 20), day(12, 3))));
    let_go(cx, "day-2026-12-03");
    assert_eq!(now(&view, cx), "<2026-11-20 Fri>--<2026-12-03 Thu>");
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, TRIP);
    let at = center(cx, "day-2026-11-25");
    press(cx, "day-2026-11-25");
    cx.simulate_keystrokes("pagedown");
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        now(&view, cx),
        "<2026-11-20 Fri>--<2026-12-30 Wed>",
        "let go in place: the day now under the pointer"
    );
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, TRIP);
    press(cx, "day-2026-11-25");
    cx.simulate_keystrokes("pagedown");
    over(cx, "day-2026-12-16");
    assert_eq!(
        band(&view, cx),
        Some((day(11, 20), day(12, 16))),
        "the band runs on"
    );
    let_go(cx, "day-2026-12-16");
    assert_eq!(now(&view, cx), "<2026-11-20 Fri>--<2026-12-16 Wed>");
}

/// Hold the end of `TRIP` and drag it to the 27th.
fn hold(cx: &mut VisualTestContext) {
    press(cx, "day-2026-11-25");
    over(cx, "day-2026-11-27");
}

/// The hold is over: the range as it was, no closed hand, and a release
/// now changes nothing.
fn let_go_of(view: &gpui::Entity<TextPage>, cx: &mut VisualTestContext, why: &str) {
    assert_ne!(
        cursor_on(cx, "calendar-days"),
        Some(CursorStyle::ClosedHand),
        "{why}: the hand"
    );
    assert_eq!(
        band(view, cx),
        Some((day(11, 20), day(11, 25))),
        "{why}: the band"
    );
    let_go(cx, "day-2026-11-28");
    assert_eq!(now(view, cx), "<2026-11-20 Fri>--<2026-11-25 Wed>", "{why}");
}

#[test]
fn a_tab_switch_while_holding_lets_go_of_the_end() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, TRIP);
    hold(cx);
    cx.simulate_keystrokes("tab");
    let p = center(cx, "date-done");
    cx.simulate_mouse_up(p, MouseButton::Left, Modifiers::none());
    cx.simulate_keystrokes("shift-tab");
    cx.run_until_parked();
    let_go_of(&view, cx, "back on the date tab");
}

#[test]
fn a_window_going_inactive_or_a_move_with_the_button_up_lets_go() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, TRIP);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    hold(cx);
    cx.deactivate_window();
    let_go_of(&view, cx, "the window went inactive");
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, TRIP);
    hold(cx);
    let p = center(cx, "day-2026-11-28");
    cx.simulate_mouse_move(p, None, Modifiers::none());
    let_go_of(&view, cx, "the release was lost");
}

#[test]
fn escape_while_holding_lets_go_and_keeps_the_picker_open() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, TRIP);
    hold(cx);
    cx.simulate_keystrokes("escape");
    assert!(picking(&view, cx), "Escape lets go first");
    let_go_of(&view, cx, "Escape");
    cx.simulate_keystrokes("escape");
    assert!(!picking(&view, cx), "then closes");
}

#[test]
fn keys_that_move_an_end_do_nothing_while_one_is_held() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, TRIP);
    hold(cx);
    cx.simulate_keystrokes("shift-left enter shift-right");
    assert_eq!(now(&view, cx), "<2026-11-20 Fri>--<2026-11-25 Wed>");
    assert!(picking(&view, cx), "Enter does not close while holding");
    over(cx, "day-2026-11-28");
    let_go(cx, "day-2026-11-28");
    assert_eq!(
        now(&view, cx),
        "<2026-11-20 Fri>--<2026-11-28 Sat>",
        "the start stays"
    );
}

#[test]
fn a_drag_let_go_off_the_days_changes_nothing() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, TRIP);
    hold(cx);
    let p = center(cx, "date-done");
    cx.simulate_mouse_move(p, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(p, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(now(&view, cx), "<2026-11-20 Fri>--<2026-11-25 Wed>");
    assert!(picking(&view, cx), "and Done is not clicked");
}

#[test]
fn a_press_that_slips_a_few_pixels_is_a_click() {
    let none = Modifiers::none();
    let edge = |cx: &mut VisualTestContext| {
        let b = bounds(cx, "day-2026-11-25").unwrap();
        gpui::point(b.right() - gpui::px(1.), b.center().y)
    };
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, TRIP);
    let p = edge(cx);
    cx.simulate_mouse_down(p, MouseButton::Left, none);
    let slip = gpui::point(p.x + gpui::px(2.), p.y);
    cx.simulate_mouse_move(slip, MouseButton::Left, none);
    cx.simulate_mouse_up(slip, MouseButton::Left, none);
    cx.run_until_parked();
    assert_eq!(
        now(&view, cx),
        "<2026-11-20 Fri>--<2026-11-25 Wed>",
        "2 px onto the 26th"
    );
    let far = gpui::point(
        p.x + ui_kit::calendar::SLOP * gpui::px(1.) + gpui::px(1.),
        p.y,
    );
    cx.simulate_mouse_down(p, MouseButton::Left, none);
    cx.simulate_mouse_move(far, MouseButton::Left, none);
    cx.simulate_mouse_up(far, MouseButton::Left, none);
    cx.run_until_parked();
    assert_eq!(
        now(&view, cx),
        "<2026-11-20 Fri>--<2026-11-26 Thu>",
        "past the slop, a drag"
    );
}

#[test]
fn an_end_a_pick_cannot_take_shows_faded_under_its_one_mark() {
    let late = "Shift <2026-11-20 Fri 12:00>--<2026-11-25 Wed 09:00> here\n";
    let faded = |cx: &mut VisualTestContext, name: &str| {
        let marks = common::marks_on(cx, name);
        assert_eq!(marks.len(), 1, "{name}: one mark");
        marks[0].disabled
    };
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, late);
    assert!(
        !faded(cx, "day-2026-11-20"),
        "a click can take the start day"
    );
    press(cx, "day-2026-11-25");
    over(cx, "day-2026-11-20");
    assert!(
        faded(cx, "day-2026-11-20"),
        "the held end cannot drop on the start"
    );
    let_go(cx, "day-2026-11-20");
    assert!(!faded(cx, "day-2026-11-20"), "let go");
    click(cx, "edit-end");
    cx.simulate_keystrokes("home left left left");
    assert!(
        faded(cx, "day-2026-11-20"),
        "Enter on the end cannot take it"
    );
}

#[test]
fn a_time_range_on_one_day_has_its_day_as_both_ends_to_drag() {
    let meet = "Meet <2026-11-20 Fri 10:00-11:00> here\n";
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, meet);
    assert_eq!(hand(cx, "day-2026-11-20"), Some(CursorStyle::OpenHand));
    press(cx, "day-2026-11-20");
    over(cx, "day-2026-11-23");
    assert_eq!(band(&view, cx), Some((day(11, 20), day(11, 23))));
    let start = common::marks_on(cx, "day-2026-11-20");
    assert!(
        !start[0].disabled,
        "the day pressed takes a drop: it stays as it is"
    );
    let_go(cx, "day-2026-11-23");
    assert_eq!(
        now(&view, cx),
        "<2026-11-20 Fri 10:00>--<2026-11-23 Mon 11:00>"
    );
    cx.simulate_keystrokes("right enter");
    assert_eq!(
        org(&view, cx),
        "Meet <2026-11-20 Fri 10:00>--<2026-11-24 Tue 11:00> here\n",
        "the keys go on with the end"
    );
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, meet);
    press(cx, "day-2026-11-20");
    over(cx, "day-2026-11-18");
    let_go(cx, "day-2026-11-18");
    assert_eq!(
        now(&view, cx),
        "<2026-11-18 Wed 10:00>--<2026-11-20 Fri 11:00>",
        "past the start: they swap"
    );
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, meet);
    click(cx, "day-2026-11-23");
    assert_eq!(
        now(&view, cx),
        "<2026-11-23 Mon 10:00-11:00>",
        "a click moves the one day"
    );
}
