//! Picker rules found in review: a planning type taken by another item,
//! Shift back to one day, the current tab, All day, and dates written
//! between multibyte text or as new.
mod common;
use common::app;
use common::pick::*;
use gpui::VisualTestContext;

fn now(view: &gpui::Entity<note_page::TextPage>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |v, _| v.picking()).unwrap()
}

#[test]
fn a_type_another_item_has_is_not_offered_and_a_retag_is_one_edit() {
    let note = "* Report\nDEADLINE: <2026-11-28 Sat> SCHEDULED: <2026-11-20 Fri>\n";
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, note);
    click(cx, "kind");
    click(cx, "kind-scheduled");
    click(cx, "date-done");
    assert_eq!(org(&view, cx), note, "the scheduled date stays");
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, note);
    click(cx, "kind");
    click(cx, "kind-closed");
    click(cx, "date-done");
    assert_eq!(
        org(&view, cx),
        "* Report\nCLOSED: [2026-11-28 Sat] SCHEDULED: <2026-11-20 Fri>\n",
        "retagged in place"
    );
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(org(&view, cx), note, "one undo step");
}

#[test]
fn shift_back_to_one_day_edits_the_start_again() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, "Trip <2026-11-20 Fri> here\n");
    cx.simulate_keystrokes("shift-right shift-left right enter");
    assert_eq!(org(&view, cx), "Trip <2026-11-21 Sat> here\n");
}

#[test]
fn shift_with_the_arrows_extends_only_among_days() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, "Trip <2026-11-20 Fri> here\n");
    click(cx, "calendar-month");
    cx.simulate_keystrokes("shift-right shift-down");
    assert_eq!(now(&view, cx), "<2026-11-20 Fri>", "months are not days");
}

#[test]
fn a_click_on_the_current_tab_gives_its_control_the_keys() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, "Trip <2026-11-20 Fri> here\n");
    click(cx, "picker-date");
    cx.simulate_keystrokes("right enter");
    assert_eq!(org(&view, cx), "Trip <2026-11-21 Sat> here\n");
}

#[test]
fn all_day_waits_for_done_like_every_other_edit() {
    let note = "Meet <2026-11-28 Sat 10:00-11:30> here\n";
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, note);
    click(cx, "picker-time");
    click(cx, "no-time");
    assert!(picking(&view, cx), "still open");
    assert_eq!(now(&view, cx), "<2026-11-28 Sat>");
    assert_eq!(org(&view, cx), note);
    cx.simulate_keystrokes("escape");
    assert_eq!(org(&view, cx), note, "Escape drops it");
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, note);
    click(cx, "picker-time");
    click(cx, "no-time");
    click(cx, "date-done");
    assert_eq!(org(&view, cx), "Meet <2026-11-28 Sat> here\n");
}

#[test]
fn a_date_between_multibyte_text_changes_only_its_own_bytes() {
    let note = "Ünïcødé 日本語<2026-11-28 Sat>—テスト 🎉\n";
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, note);
    click(cx, "day-2026-11-30");
    click(cx, "date-done");
    assert_eq!(org(&view, cx), "Ünïcødé 日本語<2026-11-30 Mon>—テスト 🎉\n");
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(org(&view, cx), note);
}

/// Open the picker on a new date at byte `at`, as the date keys do.
fn new_date<'a>(
    cx: &'a mut gpui::TestAppContext,
    note: &str,
    at: usize,
) -> (gpui::Entity<note_page::TextPage>, &'a mut VisualTestContext) {
    let (view, cx) = common::open(cx, note);
    view.update_in(cx, |v, window, cx| v.insert_date_at(at, window, cx));
    cx.run_until_parked();
    assert!(picking(&view, cx));
    (view, cx)
}

#[test]
fn a_new_date_is_written_on_done_or_enter_and_not_on_escape() {
    let today = chrono::Local::now().date_naive();
    let stamp = format!("<{}>", today.format("%Y-%m-%d %a"));
    let mut cx = app();
    let (view, cx) = new_date(&mut cx, "Call  back\n", 5);
    click(cx, "date-done");
    assert_eq!(
        org(&view, cx),
        format!("Call {stamp} back\n"),
        "as suggested"
    );
    let mut cx = app();
    let (view, cx) = new_date(&mut cx, "Call  back\n", 5);
    cx.simulate_keystrokes("enter");
    assert_eq!(org(&view, cx), format!("Call {stamp} back\n"), "Enter too");
    let mut cx = app();
    let (view, cx) = new_date(&mut cx, "Call  back\n", 5);
    cx.simulate_keystrokes("escape");
    assert_eq!(org(&view, cx), "Call  back\n");
    let mut cx = app();
    let (view, cx) = new_date(&mut cx, "Call  back\n", 5);
    click(cx, "date-remove");
    assert_eq!(org(&view, cx), "Call  back\n", "nothing to remove");
}

#[test]
fn enter_after_all_day_writes_the_date_without_a_time() {
    let mut cx = app();
    let (view, cx) = open_on(&mut cx, "Meet <2026-11-28 Sat 10:00-11:30> here\n");
    click(cx, "picker-time");
    click(cx, "no-time");
    // Enter as a keyboard sends it, down and up: a focused button acts on the release.
    let enter = gpui::Keystroke::parse("enter").unwrap();
    cx.simulate_event(gpui::KeyDownEvent {
        keystroke: enter.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(gpui::KeyUpEvent { keystroke: enter });
    cx.run_until_parked();
    assert!(!picking(&view, cx), "Enter is Done");
    assert_eq!(org(&view, cx), "Meet <2026-11-28 Sat> here\n");
}

#[test]
fn a_new_date_goes_only_between_characters_of_the_text() {
    let note = "日本語 text\n";
    for at in [1, 2, note.len() + 1, usize::MAX] {
        let mut cx = app();
        let (view, cx) = common::open(&mut cx, note);
        view.update_in(cx, |v, window, cx| v.insert_date_at(at, window, cx));
        cx.run_until_parked();
        assert!(!picking(&view, cx), "no picker at byte {at}");
        assert_eq!(org(&view, cx), note);
    }
    let today = chrono::Local::now().date_naive();
    let mut cx = app();
    let (view, cx) = new_date(&mut cx, note, "日本語".len());
    click(cx, "date-done");
    assert_eq!(
        org(&view, cx),
        format!("日本語<{}> text\n", today.format("%Y-%m-%d %a"))
    );
}
