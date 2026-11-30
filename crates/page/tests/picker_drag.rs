//! Picking a range in the calendar: a press, a drag and a release; Shift
//! with the arrows; and a pointer that is always on a day.
mod common;
use chrono::NaiveDate;
use common::app;
use common::pick::*;
use gpui::{Modifiers, MouseButton, VisualTestContext, point, px};

fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 11, d).unwrap()
}

/// Press on one day, move over others, and let go on the last.
fn drag(cx: &mut VisualTestContext, days: &[&'static str]) {
    let none = Modifiers::none();
    let first = center(cx, days[0]);
    cx.simulate_mouse_down(first, MouseButton::Left, none);
    for name in &days[1..] {
        let p = center(cx, name);
        cx.simulate_mouse_move(p, MouseButton::Left, none);
    }
    let last = center(cx, days[days.len() - 1]);
    cx.simulate_mouse_up(last, MouseButton::Left, none);
    cx.run_until_parked();
}

#[test]
fn a_drag_across_days_picks_the_range_and_shows_it_while_dragging() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, "Trip <2026-11-20 Fri> here\n");
    let none = Modifiers::none();
    let from = center(cx, "day-2026-11-23");
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    let to = center(cx, "day-2026-11-27");
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    cx.run_until_parked();
    let days = view.read_with(cx, |v, _| v.picker_days()).unwrap();
    assert_eq!(
        days.1,
        Some((day(23), day(27))),
        "the band follows the drag"
    );
    assert_eq!(
        view.read_with(cx, |v, _| v.picking()).unwrap(),
        "<2026-11-20 Fri>",
        "nothing is picked before the release"
    );
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |v, _| v.picking()).unwrap(),
        "<2026-11-23 Mon>--<2026-11-27 Fri>"
    );
    // Backwards, over a day the start alone could not take.
    drag(cx, &["day-2026-11-30", "day-2026-11-26", "day-2026-11-25"]);
    click(cx, "date-done");
    assert_eq!(
        org(&view, cx),
        "Trip <2026-11-25 Wed>--<2026-11-30 Mon> here\n"
    );
}

#[test]
fn a_drag_keeps_each_ends_time() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, "Meet <2026-11-20 Fri 10:00-11:30> here\n");
    drag(cx, &["day-2026-11-24", "day-2026-11-26"]);
    assert_eq!(
        view.read_with(cx, |v, _| v.picking()).unwrap(),
        "<2026-11-24 Tue 10:00>--<2026-11-26 Thu 11:30>"
    );
}

#[test]
fn a_planning_date_takes_the_day_a_drag_ends_on() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, "* Report\nDEADLINE: <2026-11-20 Fri>\n");
    drag(cx, &["day-2026-11-23", "day-2026-11-25"]);
    assert_eq!(
        view.read_with(cx, |v, _| v.picking()).unwrap(),
        "<2026-11-25 Wed>",
        "a planning date is one day"
    );
}

#[test]
fn shift_with_the_arrows_moves_the_end() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, "Trip <2026-11-20 Fri> here\n");
    let now = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.picking()).unwrap();
    cx.simulate_keystrokes("shift-right shift-right");
    assert_eq!(now(cx), "<2026-11-20 Fri>--<2026-11-22 Sun>");
    cx.simulate_keystrokes("shift-down");
    assert_eq!(now(cx), "<2026-11-20 Fri>--<2026-11-29 Sun>");
    cx.simulate_keystrokes("shift-up shift-left shift-left");
    assert_eq!(now(cx), "<2026-11-20 Fri>", "back on the start, one day");
    cx.simulate_keystrokes("shift-left");
    assert_eq!(now(cx), "<2026-11-20 Fri>", "never before the start");
    cx.simulate_keystrokes("shift-right enter");
    assert_eq!(
        org(&view, cx),
        "Trip <2026-11-20 Fri>--<2026-11-21 Sat> here\n",
        "Enter keeps the end it is on"
    );
}

#[test]
fn the_pointer_is_on_a_day_at_every_pixel_between_days() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, "Trip <2026-11-20 Fri> here\n");
    click(cx, "edit-end");
    let none = Modifiers::none();
    let (a, b) = (
        bounds(cx, "day-2026-11-23").unwrap(),
        bounds(cx, "day-2026-11-29").unwrap(),
    );
    let mut x = a.left() + px(0.5);
    let mut seen = Vec::new();
    while x < b.right() {
        for y in [a.top() + px(0.5), a.center().y, a.bottom() - px(0.5)] {
            cx.simulate_mouse_move(point(x, y), None, none);
            let (hover, band) = view.read_with(cx, |v, _| v.picker_days()).unwrap();
            let hover = hover.unwrap_or_else(|| panic!("no day under {x:?}, {y:?}"));
            assert_eq!(
                band.map(|b| b.1),
                Some(hover),
                "the band ends under the pointer"
            );
            if seen.last() != Some(&hover) {
                seen.push(hover);
            }
        }
        x += px(1.);
    }
    assert_eq!(
        seen,
        (23..30).map(day).collect::<Vec<_>>(),
        "each day in turn"
    );
    // Down from one week to the next, between the rows.
    let below = bounds(cx, "day-2026-11-30").unwrap();
    let mut y = a.top() + px(0.5);
    while y < below.bottom() {
        cx.simulate_mouse_move(point(a.center().x, y), None, none);
        let hover = view.read_with(cx, |v, _| v.picker_days()).unwrap().0;
        assert!(
            hover == Some(day(23)) || hover == Some(day(30)),
            "{y:?}: {hover:?}"
        );
        y += px(1.);
    }
}
