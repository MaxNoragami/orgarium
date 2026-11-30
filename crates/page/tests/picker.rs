//! The date picker driven by mouse: tabs, calendar, clock face, repeat.
mod common;
use common::app;
use common::pick::*;
use gpui::{Modifiers, MouseButton, point, px};

#[test]
fn picking_a_day_keeps_the_picker_open_until_done() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, "* Report\nDEADLINE: <2026-11-28 Sat>\n");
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
    let (view, cx) = open_on(&mut cx, "* Report\nDEADLINE: <2026-11-28 Sat 10:00>\n");
    let sel = view.read_with(cx, |v, _| v.editor.sel);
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
    let (view, cx) = open_on(&mut cx, "* Gym\nSCHEDULED: <2026-11-28 Sat>\n");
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
    let (view, cx) = open_on(&mut cx, "* Report\nDEADLINE: <2026-11-28 Sat>\n");
    click(cx, "kind");
    click(cx, "kind-scheduled");
    click(cx, "date-done");
    assert_eq!(org(&view, cx), "* Report\nSCHEDULED: <2026-11-28 Sat>\n");
}

#[test]
fn an_event_gets_an_end_time_and_an_end_date() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, "Party <2026-11-28 Sat 20:00> here\n");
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
fn the_picker_opens_under_its_date_pill() {
    let mut cx = app();
    let note = "* Report :work:\nDEADLINE: <2026-11-28 Sat>\n";
    let (view, cx) = open_on(&mut cx, note);
    let pill = pill(&view, cx, note);
    let card = bounds(cx, "picker").expect("picker open");
    assert!(card.top() > pill.y, "below the pill: {card:?} {pill:?}");
    assert!(
        card.top() - pill.y < px(30.),
        "right below it: {card:?} {pill:?}"
    );
    assert!(card.right() <= px(900.), "inside the window: {card:?}");
}

#[test]
fn a_click_outside_closes_popovers_and_changes_nothing() {
    let note = "* TODO Report\nDEADLINE: <2026-11-28 Sat>\n\nText here\n";
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, note);
    click(cx, "day-2026-11-30");
    let sel = view.read_with(cx, |v, _| v.editor.sel);
    cx.simulate_click(point(px(850.), px(760.)), Modifiers::none());
    cx.run_until_parked();
    assert!(!picking(&view, cx), "the picker closed");
    assert_eq!(org(&view, cx), note);
    assert_eq!(
        view.read_with(cx, |v, _| v.editor.sel),
        sel,
        "the press only closed it"
    );
    // The state menu too, with the caret off the heading so its chips show.
    view.update(cx, |v, cx| v.set_caret(note.len(), cx));
    let p = view
        .read_with(cx, |v, _| v.chip_point(0, 0))
        .expect("todo chip");
    cx.simulate_click(p, Modifiers::none());
    assert!(bounds(cx, "menu-TODO").is_some(), "the state menu opens");
    cx.simulate_click(point(px(850.), px(760.)), Modifiers::none());
    assert!(bounds(cx, "menu-TODO").is_none(), "and closes");
    assert_eq!(org(&view, cx), note);
}

#[test]
fn the_picker_warns_of_odd_times_in_one_line() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, "* Report\nDEADLINE: <2026-11-28 Sat 00:00>\n");
    let warning = view.read_with(cx, |v, _| v.picker_warning());
    assert_eq!(warning, Some("Due at 00:00, the start of the day"));
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, "Call <2026-11-28 Sat 11:30-01:00> here\n");
    let warning = view.read_with(cx, |v, _| v.picker_warning());
    assert_eq!(warning, Some("Ends before it starts"));
}

/// Open the picker on the first date of what the page holds now.
fn press_pill(view: &gpui::Entity<note_page::TextPage>, cx: &mut gpui::VisualTestContext) {
    cx.run_until_parked();
    let text = org(view, cx);
    let p = pill(view, cx, &text);
    cx.simulate_click(p, Modifiers::none());
    cx.run_until_parked();
    assert!(picking(view, cx));
}

#[test]
fn undo_waits_while_the_picker_is_open() {
    let mut cx = app();
    let (view, cx) = common::open(&mut cx, "Meet <2026-11-28 Sat> here\n");
    cx.simulate_keystrokes("ctrl-home");
    cx.simulate_input("Big ");
    press_pill(&view, cx);
    cx.simulate_keystrokes("ctrl-z");
    click(cx, "date-remove");
    assert_eq!(org(&view, cx), "Big Meet  here\n");
}

#[test]
fn a_picker_whose_text_changed_closes_without_writing() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, "Meet <2026-11-28 Sat> here\n");
    click(cx, "day-2026-11-30");
    view.update(cx, |v, _| {
        v.editor.set_selection(org_text::Selection::caret(0));
        v.editor.type_text("Big ");
    });
    click(cx, "date-done");
    assert!(!picking(&view, cx));
    assert_eq!(org(&view, cx), "Big Meet <2026-11-28 Sat> here\n");
}

#[test]
fn a_menu_holds_the_text_while_open_and_closes_if_it_changes_anyway() {
    let note = "* TODO [#A] Pack\nText\n";
    let mut cx = app();
    let (view, cx) = common::open(&mut cx, note);
    cx.simulate_keystrokes("ctrl-end");
    cx.simulate_input("!");
    let priority = view.read_with(cx, |v, _| v.chip_point(0, 1)).unwrap();
    cx.simulate_click(priority, Modifiers::none());
    cx.simulate_keystrokes("ctrl-z");
    click(cx, "menu-B");
    assert_eq!(org(&view, cx), "* TODO [#B] Pack\nText\n!");
    cx.simulate_click(priority, Modifiers::none());
    view.update(cx, |v, _| v.editor.type_text("?"));
    click(cx, "menu-C");
    assert_eq!(org(&view, cx), "* TODO [#B] Pack\nText\n!?");
}
