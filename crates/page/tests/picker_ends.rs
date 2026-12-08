//! Grabbing an end of a range in the calendar: a press on the start or the
//! end day holds that end, the band follows it, and the other end stays.
//! The rules for each end are checked against the picker's oracle in
//! `src/picker/props.rs`; these tests hold what the window adds.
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
    // A time range on one day has its day as both ends.
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, "Meet <2026-11-20 Fri 10:00-11:00> here\n");
    assert_eq!(hand(cx, "day-2026-11-20"), Some(CursorStyle::OpenHand));
    // A lone day has no ends to grab.
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, "Trip <2026-11-20 Fri> here\n");
    assert_eq!(hand(cx, "day-2026-11-20"), Some(CursorStyle::PointingHand));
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

/// A way to end a hold on the end of `TRIP`, and whether the picker must stay open.
type Way = (&'static str, fn(&mut VisualTestContext), bool);

const WAYS: [Way; 5] = [
    (
        "a tab switch",
        |cx| {
            cx.simulate_keystrokes("tab");
            let p = center(cx, "date-done");
            cx.simulate_mouse_up(p, MouseButton::Left, Modifiers::none());
            cx.simulate_keystrokes("shift-tab");
            cx.run_until_parked();
        },
        false,
    ),
    (
        "the window going inactive",
        |cx| cx.deactivate_window(),
        false,
    ),
    (
        "a move with the button up",
        |cx| {
            let p = center(cx, "day-2026-11-28");
            cx.simulate_mouse_move(p, None, Modifiers::none());
        },
        false,
    ),
    ("Escape", |cx| cx.simulate_keystrokes("escape"), true),
    (
        "a release off the days, on Done",
        |cx| {
            let p = center(cx, "date-done");
            cx.simulate_mouse_move(p, MouseButton::Left, Modifiers::none());
            cx.simulate_mouse_up(p, MouseButton::Left, Modifiers::none());
            cx.run_until_parked();
        },
        true,
    ),
];

#[test]
fn each_way_to_let_go_of_a_held_end_leaves_the_range() {
    for (why, way, stays_open) in WAYS {
        let mut cx = app();
        let (view, cx) = open_on(&mut cx, TRIP);
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        hold(cx);
        way(cx);
        if stays_open {
            assert!(picking(&view, cx), "{why}: the picker stays open");
        }
        let_go_of(&view, cx, why);
    }
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, TRIP);
    hold(cx);
    cx.simulate_keystrokes("escape escape");
    assert!(!picking(&view, cx), "a second Escape closes the picker");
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
