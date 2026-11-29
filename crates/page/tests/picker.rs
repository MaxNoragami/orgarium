//! The date picker driven by mouse: tabs, calendar, clock face, repeat.
mod common;
use common::pick::*;
use common::{app, open};
use gpui::{Modifiers, MouseButton, point, px};

/// Dates the writer would spell differently from how they are written.
const ODD: [&str; 6] = [
    "Trip <2026-11-25 Wed>--<2026-11-20 Fri> here\n",
    "Trip <2026-11-20 Fri>--<2026-11-25 Wed +1w> here\n",
    "Gym <2026-11-20 Fri 10:00 .+2d/3d> here\n",
    "Due <2026-11-20 Fri --2d> here\n",
    "Due <2026-11-20 Mon -3d> here\n",
    "Call <2026-11-20  Fri   9:00> here\n",
];

#[test]
fn picking_a_day_keeps_the_picker_open_until_done() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "* Report\nDEADLINE: <2026-11-28 Sat>\n");
    cx.simulate_keystrokes("alt-d");
    click(cx, "day-2026-11-30");
    assert!(picking(&view, cx), "a day alone does not close the picker");
    assert_eq!(org(&view, cx), "* Report\nDEADLINE: <2026-11-28 Sat>\n");
    click(cx, "date-done");
    assert!(!picking(&view, cx));
    assert_eq!(org(&view, cx), "* Report\nDEADLINE: <2026-11-30 Mon>\n");
}

#[test]
fn dragging_the_dial_sets_the_time_and_leaves_the_text_alone() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "* Report\nDEADLINE: <2026-11-28 Sat 10:00>\n");
    let sel = view.read_with(cx, |v, _| v.editor.sel);
    cx.simulate_keystrokes("alt-d");
    click(cx, "picker-time");
    let c = center(cx, "dial");
    let none = Modifiers::none();
    // From 12 round to 3 on the outer ring, then let go.
    cx.simulate_mouse_down(point(c.x, c.y - px(92.)), MouseButton::Left, none);
    cx.simulate_mouse_move(point(c.x + px(65.), c.y - px(65.)), MouseButton::Left, none);
    cx.simulate_mouse_move(point(c.x + px(92.), c.y), MouseButton::Left, none);
    cx.simulate_mouse_up(point(c.x + px(92.), c.y), MouseButton::Left, none);
    cx.run_until_parked();
    // The minutes now: half past, at six o'clock.
    cx.simulate_click(point(c.x, c.y + px(92.)), none);
    cx.run_until_parked();
    assert!(
        picking(&view, cx),
        "letting go of the minute hand keeps it open"
    );
    assert_eq!(
        view.read_with(cx, |v, _| v.editor.sel),
        sel,
        "page untouched"
    );
    click(cx, "date-done");
    assert_eq!(
        org(&view, cx),
        "* Report\nDEADLINE: <2026-11-28 Sat 03:30>\n"
    );
}

#[test]
fn the_repeat_tab_sets_a_repeater_and_a_reminder() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "* Gym\nSCHEDULED: <2026-11-28 Sat>\n");
    cx.simulate_keystrokes("alt-s");
    click(cx, "picker-repeat");
    click(cx, "repeat-Week");
    click(cx, "kind-From done");
    click(cx, "warn-1 day");
    click(cx, "date-done");
    assert_eq!(
        org(&view, cx),
        "* Gym\nSCHEDULED: <2026-11-28 Sat .+1w -1d>\n"
    );
}

#[test]
fn a_deadline_can_become_scheduled() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "* Report\nDEADLINE: <2026-11-28 Sat>\n");
    cx.simulate_keystrokes("alt-d");
    click(cx, "kind");
    click(cx, "kind-scheduled");
    click(cx, "date-done");
    assert_eq!(org(&view, cx), "* Report\nSCHEDULED: <2026-11-28 Sat>\n");
}

#[test]
fn an_event_gets_an_end_time_and_an_end_date() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "Party <2026-11-28 Sat 20:00> here\n");
    cx.run_until_parked();
    let p = view
        .read_with(cx, |v, _| v.point_of(org_edit::Pos::new(0, 7)))
        .unwrap();
    cx.simulate_click(p, Modifiers::none());
    cx.run_until_parked();
    assert!(picking(&view, cx), "the picker opens on the date");
    click(cx, "edit-end");
    click(cx, "day-2026-11-29");
    click(cx, "picker-time");
    click(cx, "edit-end");
    cx.simulate_keystrokes("0 2 3 0");
    click(cx, "date-done");
    assert_eq!(
        org(&view, cx),
        "Party <2026-11-28 Sat 20:00>--<2026-11-29 Sun 02:30> here\n"
    );
}

#[test]
fn the_picker_opens_under_its_date_chip() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "* Report :work:\nDEADLINE: <2026-11-28 Sat>\n");
    cx.run_until_parked();
    let chip = view
        .read_with(cx, |v, _| {
            let n = v.chip_kinds(0).iter().position(|k| k == "planning")?;
            v.chip_point(0, n)
        })
        .expect("the deadline chip is on the heading's line");
    cx.simulate_click(chip, Modifiers::none());
    cx.run_until_parked();
    let card = bounds(cx, "picker").expect("picker open");
    assert!(card.top() > chip.y, "below the chip: {card:?} {chip:?}");
    assert!(
        card.top() - chip.y < px(30.),
        "right below it: {card:?} {chip:?}"
    );
    let right = card.right();
    assert!(right <= px(900.), "inside the window: {card:?}");
}

#[test]
fn a_click_outside_closes_popovers_and_changes_nothing() {
    let mut cx = app();
    let (view, cx) = open(
        &mut cx,
        "* TODO Report\nDEADLINE: <2026-11-28 Sat>\n\nText here\n",
    );
    cx.simulate_keystrokes("alt-d");
    click(cx, "day-2026-11-30");
    let sel = view.read_with(cx, |v, _| v.editor.sel);
    cx.simulate_click(point(px(850.), px(760.)), Modifiers::none());
    cx.run_until_parked();
    assert!(!picking(&view, cx), "the picker closed");
    assert_eq!(
        org(&view, cx),
        "* TODO Report\nDEADLINE: <2026-11-28 Sat>\n\nText here\n"
    );
    assert_eq!(
        view.read_with(cx, |v, _| v.editor.sel),
        sel,
        "the press only closed it"
    );
    // The state menu too.
    let p = view
        .read_with(cx, |v, _| v.chip_point(0, 0))
        .expect("todo chip");
    cx.simulate_click(p, Modifiers::none());
    assert_eq!(view.read_with(cx, |v, _| v.popover()), "menu");
    cx.simulate_click(point(px(850.), px(760.)), Modifiers::none());
    assert_eq!(view.read_with(cx, |v, _| v.popover()), "none");
    assert_eq!(
        org(&view, cx),
        "* TODO Report\nDEADLINE: <2026-11-28 Sat>\n\nText here\n"
    );
}

#[test]
fn escape_takes_back_a_date_alt_dot_just_put_in() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "Meet \n");
    cx.simulate_keystrokes("end alt-.");
    assert!(picking(&view, cx));
    cx.simulate_keystrokes("escape");
    assert_eq!(org(&view, cx), "Meet \n");
    cx.simulate_keystrokes("alt-. enter");
    assert!(org(&view, cx).starts_with("Meet <"), "Enter keeps it");
}

#[test]
fn the_picker_warns_of_odd_times_in_one_line() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "* Report\nDEADLINE: <2026-11-28 Sat 00:00>\n");
    cx.simulate_keystrokes("alt-d");
    let warning = view.read_with(cx, |v, _| v.picker_warning());
    assert_eq!(warning, Some("Due at 00:00, the start of the day"));
    click(cx, "date-done");
    let mut cx = app();
    let (view, cx) = open(&mut cx, "Call <2026-11-28 Sat 11:30-01:00> here\n");
    cx.run_until_parked();
    let p = view
        .read_with(cx, |v, _| v.point_of(org_edit::Pos::new(0, 6)))
        .unwrap();
    cx.simulate_click(p, Modifiers::none());
    cx.run_until_parked();
    let warning = view.read_with(cx, |v, _| v.picker_warning());
    assert_eq!(warning, Some("Ends before it starts"));
}

#[test]
fn a_picker_closed_without_a_change_leaves_the_text_byte_for_byte() {
    for org_text in ODD {
        for close in ["escape", "outside", "date-done", "enter"] {
            let mut cx = app();
            let (view, cx) = open_on(&mut cx, org_text);
            match close {
                "escape" | "enter" => cx.simulate_keystrokes(close),
                "outside" => cx.simulate_click(point(px(850.), px(700.)), Modifiers::none()),
                name => click(cx, Box::leak(name.to_owned().into_boxed_str())),
            }
            cx.run_until_parked();
            assert!(!picking(&view, cx), "{close} closes the picker");
            assert_eq!(org(&view, cx), org_text, "closed by {close}");
        }
    }
}

#[test]
fn a_new_planning_date_is_written_even_as_suggested() {
    for close in ["date-done", "enter"] {
        let mut cx = app();
        let (view, cx) = open(&mut cx, "* Report\n");
        cx.simulate_keystrokes("alt-d");
        assert!(picking(&view, cx));
        match close {
            "enter" => cx.simulate_keystrokes("enter"),
            name => click(cx, Box::leak(name.to_owned().into_boxed_str())),
        }
        let text = org(&view, cx);
        assert!(text.starts_with("* Report\nDEADLINE: <"), "{close}: {text}");
    }
}
