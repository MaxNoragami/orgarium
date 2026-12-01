//! Date ranges in the picker: the start and the end move on their own,
//! each within the other, by click, keys and Enter. Grabbing an end is in
//! picker_ends.rs.
mod common;
use common::app;
use common::pick::*;
use gpui::Modifiers;

#[test]
fn start_and_end_move_on_their_own_within_each_other() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, "Trip <2026-11-20 Fri>--<2026-11-25 Wed> here\n");
    // A new start: the end stays.
    click(cx, "day-2026-11-22");
    assert_eq!(
        view.read_with(cx, |v, _| v.picking()).unwrap(),
        "<2026-11-22 Sun>--<2026-11-25 Wed>"
    );
    // A day after the end moves the end: the start stays.
    click(cx, "day-2026-11-28");
    click(cx, "date-done");
    assert_eq!(
        org(&view, cx),
        "Trip <2026-11-22 Sun>--<2026-11-28 Sat> here\n"
    );
}

#[test]
fn after_an_end_is_picked_the_start_stays_before_it() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, "Trip <2026-11-20 Fri> here\n");
    click(cx, "edit-end");
    let preview = center(cx, "day-2026-11-26");
    cx.simulate_mouse_move(preview, None, Modifiers::none());
    click(cx, "day-2026-11-24");
    click(cx, "day-2026-11-27");
    assert_eq!(
        view.read_with(cx, |v, _| v.picking()).unwrap(),
        "<2026-11-20 Fri>--<2026-11-27 Fri>",
        "a click past the end moves the end, never the start"
    );
    click(cx, "day-2026-11-21");
    assert_eq!(
        view.read_with(cx, |v, _| v.picking()).unwrap(),
        "<2026-11-21 Sat>--<2026-11-27 Fri>"
    );
}

#[test]
fn no_key_moves_a_start_past_its_end() {
    let meet = "Meet <2026-12-01 Tue 10:00>--<2026-12-01 Tue 11:30> here\n";
    for keys in ["end enter", "pagedown enter", "right enter", "down enter"] {
        let mut cx = app();
        let (view, cx) = open_on(&mut cx, meet);
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
        let now = view.read_with(cx, |v, _| v.picking());
        let stamp = "<2026-12-01 Tue 10:00>--<2026-12-01 Tue 11:30>";
        assert_eq!(
            now.as_deref(),
            Some(stamp),
            "{keys}: days after the end are disabled"
        );
        click(cx, "picker-time");
        cx.simulate_keystrokes("1 2 0 0");
        cx.run_until_parked();
        let now = view.read_with(cx, |v, _| v.picking()).unwrap();
        assert_eq!(
            now, "<2026-12-01 Tue 11:00>--<2026-12-01 Tue 11:30>",
            "{keys}"
        );
        click(cx, "date-done");
        assert_eq!(
            org(&view, cx),
            "Meet <2026-12-01 Tue 11:00>--<2026-12-01 Tue 11:30> here\n"
        );
    }
}

#[test]
fn enter_on_a_new_end_day_leaves_the_start() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, "Trip <2026-11-20 Fri>--<2026-11-25 Wed> here\n");
    click(cx, "edit-end");
    cx.simulate_keystrokes("right enter");
    assert_eq!(
        org(&view, cx),
        "Trip <2026-11-20 Fri>--<2026-11-26 Thu> here\n"
    );
}

#[test]
fn the_end_can_take_the_start_day_when_the_times_allow() {
    let mut cx = app();
    let (view, cx) = open_on(
        &mut cx,
        "Trip <2026-11-20 Fri 10:00>--<2026-11-25 Wed 11:30> here\n",
    );
    click(cx, "edit-end");
    cx.simulate_keystrokes("home left left left");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        org(&view, cx),
        "Trip <2026-11-20 Fri 10:00>--<2026-11-20 Fri 11:30> here\n"
    );
}

#[test]
fn enter_on_the_clock_never_writes_an_end_before_the_start() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, "Late <2026-11-20 Fri 23:30> here\n");
    click(cx, "picker-time");
    click(cx, "edit-end");
    cx.simulate_keystrokes("enter enter");
    assert_eq!(org(&view, cx), "Late <2026-11-20 Fri 23:30-23:30> here\n");
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, "Meet <2026-12-01 Tue 10:00-11:30> here\n");
    click(cx, "picker-time");
    click(cx, "edit-end");
    cx.simulate_keystrokes("enter enter");
    assert_eq!(org(&view, cx), "Meet <2026-12-01 Tue 10:00-11:30> here\n");
}

#[test]
fn enter_after_a_clicked_end_keeps_the_range() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, "Trip <2026-11-20 Fri>--<2026-11-25 Wed> here\n");
    click(cx, "edit-end");
    click(cx, "day-2026-11-27");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        org(&view, cx),
        "Trip <2026-11-20 Fri>--<2026-11-27 Fri> here\n"
    );
}

#[test]
fn enter_on_a_reversed_end_keeps_it_and_moves_nothing() {
    let reversed = "Trip <2026-12-04 Fri>--<2026-12-01 Tue> here\n";
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, reversed);
    click(cx, "edit-end");
    cx.simulate_keystrokes("enter");
    assert!(!picking(&view, cx));
    assert_eq!(org(&view, cx), reversed);
}

#[test]
fn a_reversed_range_takes_only_its_own_days_or_valid_ones() {
    let reversed = "Trip <2026-12-04 Fri>--<2026-12-01 Tue> here\n";
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, reversed);
    click(cx, "day-2026-12-03");
    let now = view.read_with(cx, |v, _| v.picking()).unwrap();
    assert_eq!(
        now, "<2026-12-04 Fri>--<2026-12-01 Tue>",
        "no new reversed start"
    );
    click(cx, "day-2026-12-04");
    let now = view.read_with(cx, |v, _| v.picking()).unwrap();
    assert_eq!(
        now, "<2026-12-04 Fri>--<2026-12-01 Tue>",
        "its own start is kept"
    );
    click(cx, "day-2026-11-30");
    click(cx, "day-2026-12-02");
    let now = view.read_with(cx, |v, _| v.picking()).unwrap();
    assert_eq!(now, "<2026-11-30 Mon>--<2026-12-02 Wed>", "in order again");
    click(cx, "date-done");
    assert_eq!(
        org(&view, cx),
        "Trip <2026-11-30 Mon>--<2026-12-02 Wed> here\n"
    );
}

#[test]
fn a_reversed_range_takes_no_new_time_until_its_dates_are_fixed() {
    let reversed = "Trip <2026-12-04 Fri 11:30>--<2026-12-01 Tue 10:00> here\n";
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, reversed);
    click(cx, "picker-time");
    cx.simulate_keystrokes("0 9 1 5 enter");
    assert_eq!(
        org(&view, cx),
        reversed,
        "no other reversed range is written"
    );
}

#[test]
fn an_added_end_date_is_a_later_day() {
    let trip = "Trip <2026-11-20 Fri 10:00> here\n";
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, trip);
    click(cx, "edit-end");
    click(cx, "day-2026-11-20");
    cx.simulate_keystrokes("enter");
    assert!(picking(&view, cx), "the start day is no end date");
    click(cx, "day-2026-11-21");
    click(cx, "date-done");
    assert_eq!(
        org(&view, cx),
        "Trip <2026-11-20 Fri 10:00>--<2026-11-21 Sat> here\n"
    );
}
