//! The heading, checkbox, date, and page keys on the text page: each edits the text as its command does, and the date keys open the picker.
mod common;
use common::pick::{click, org, picking};
use common::{app, open};
use gpui::{Entity, VisualTestContext};
use note_page::TextPage;
use org_text::Selection;

fn caret(view: &Entity<TextPage>, cx: &mut VisualTestContext, at: usize) {
    view.update(cx, |v, cx| v.set_caret(at, cx));
    cx.run_until_parked();
}

fn head(view: &Entity<TextPage>, cx: &mut VisualTestContext) -> usize {
    view.read_with(cx, |v, _| v.editor.sel.head)
}

#[test]
fn state_and_priority_keys_cycle_the_heading_the_caret_is_under() {
    let text = "* Plan\nbody\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, text);
    caret(&view, cx, text.find("body").unwrap());
    cx.simulate_keystrokes("alt-t");
    assert_eq!(org(&view, cx), "* TODO Plan\nbody\n");
    cx.simulate_keystrokes("alt-t");
    let done = org(&view, cx);
    assert!(done.starts_with("* DONE Plan\nCLOSED: ["), "{done:?}");
    cx.simulate_keystrokes("alt-shift-t");
    assert_eq!(
        org(&view, cx),
        "* TODO Plan\nbody\n",
        "leaving DONE removes CLOSED:"
    );
    cx.simulate_keystrokes("alt-p");
    assert_eq!(org(&view, cx), "* TODO [#B] Plan\nbody\n");
    cx.simulate_keystrokes("alt-p alt-p");
    assert_eq!(
        org(&view, cx),
        "* TODO Plan\nbody\n",
        "past the highest is none"
    );
    cx.simulate_keystrokes("alt-shift-p alt-shift-p");
    assert_eq!(org(&view, cx), "* TODO [#C] Plan\nbody\n");
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(
        org(&view, cx),
        "* TODO [#B] Plan\nbody\n",
        "each key is one step"
    );
}

#[test]
fn the_tags_key_opens_the_tags_as_text_and_typing_adds_one() {
    let text = "* Plan :a:\nbody\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, text);
    caret(&view, cx, text.find("body").unwrap());
    cx.simulate_keystrokes("alt-q");
    assert_eq!(head(&view, cx), text.find("a:\n").unwrap() + 1);
    cx.simulate_input(":b");
    assert_eq!(org(&view, cx), "* Plan :a:b:\nbody\n");
}

#[test]
fn the_checkbox_key_toggles_the_item_at_the_caret() {
    let text = "- [ ] milk\n  cold\n- eggs\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, text);
    caret(&view, cx, text.find("cold").unwrap());
    cx.simulate_keystrokes("alt-x");
    assert_eq!(org(&view, cx), "- [X] milk\n  cold\n- eggs\n");
    caret(&view, cx, text.find("eggs").unwrap());
    cx.simulate_keystrokes("alt-x");
    assert_eq!(
        org(&view, cx),
        "- [X] milk\n  cold\n- eggs\n",
        "no box, no change"
    );
}

#[test]
fn tab_moves_a_heading_and_alt_shift_arrows_move_its_subtree() {
    let text = "* a\n** b\n- item\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, text);
    caret(&view, cx, text.find('b').unwrap());
    cx.simulate_keystrokes("shift-tab");
    assert_eq!(org(&view, cx), "* a\n* b\n- item\n");
    cx.simulate_keystrokes("shift-tab");
    assert_eq!(org(&view, cx), "* a\n* b\n- item\n", "no level 0");
    cx.simulate_keystrokes("tab");
    assert_eq!(org(&view, cx), "* a\n** b\n- item\n");
    caret(&view, cx, 2);
    cx.simulate_keystrokes("alt-shift-right");
    assert_eq!(org(&view, cx), "** a\n*** b\n- item\n");
    cx.simulate_keystrokes("alt-shift-left");
    assert_eq!(org(&view, cx), "* a\n** b\n- item\n");
    caret(&view, cx, text.find("item").unwrap());
    cx.simulate_keystrokes("tab");
    assert_eq!(
        org(&view, cx),
        "* a\n** b\n  - item\n",
        "Tab on an item still nests it"
    );
}

#[test]
fn a_deadline_key_on_a_heading_adds_one_on_done_and_nothing_on_escape() {
    let text = "* Plan\nbody\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, text);
    caret(&view, cx, 2);
    cx.simulate_keystrokes("alt-d");
    assert!(picking(&view, cx), "the picker opens");
    cx.simulate_keystrokes("alt-t");
    assert_eq!(org(&view, cx), text, "the picker has the keys");
    cx.simulate_keystrokes("escape");
    assert!(!picking(&view, cx));
    assert_eq!(org(&view, cx), text, "Escape writes nothing");
    cx.simulate_keystrokes("alt-d");
    click(cx, "date-done");
    let after = org(&view, cx);
    let line = after.lines().nth(1).unwrap();
    assert!(
        line.starts_with("DEADLINE: <") && line.ends_with('>'),
        "the suggested date is written: {after:?}"
    );
    assert!(after.ends_with("\nbody\n"));
}

#[test]
fn a_schedule_key_opens_the_date_the_heading_has() {
    let text = "* Plan\nSCHEDULED: <2026-11-20 Fri>\nbody\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, text);
    caret(&view, cx, text.find("SCHEDULED").unwrap());
    cx.simulate_keystrokes("alt-s");
    let shown = view.read_with(cx, |v, _| v.picking());
    assert_eq!(shown.as_deref(), Some("<2026-11-20 Fri>"));
    click(cx, "date-done");
    assert_eq!(
        org(&view, cx),
        text,
        "Done on an unchanged date leaves the text"
    );
}

#[test]
fn date_keys_in_text_insert_a_date_at_the_caret() {
    for key in ["alt-.", "alt-s", "alt-d"] {
        let text = "* Plan\nMeet on \n";
        let mut cx = app();
        let (view, cx) = open(&mut cx, text);
        let at = text.find(" \n").unwrap() + 1;
        caret(&view, cx, at);
        cx.simulate_keystrokes(key);
        assert!(picking(&view, cx), "{key} opens the picker");
        click(cx, "date-done");
        let after = org(&view, cx);
        assert!(after.starts_with("* Plan\nMeet on <20"), "{key}: {after:?}");
        assert!(after.ends_with(">\n"), "{key}: {after:?}");
        assert!(!after.contains("SCHEDULED") && !after.contains("DEADLINE"));
    }
}

#[test]
fn page_down_and_up_move_the_caret_by_a_page() {
    let text: String = (0..200).map(|n| format!("Line {n}\n")).collect();
    let mut cx = app();
    let (view, cx) = open(&mut cx, &text);
    caret(&view, cx, 0);
    let line = |cx: &mut VisualTestContext| {
        let h = head(&view, cx);
        text[..h].matches('\n').count()
    };
    cx.simulate_keystrokes("pagedown");
    let down = line(cx);
    assert!(down > 10 && down < 60, "a page down: line {down}");
    cx.simulate_keystrokes("pagedown");
    assert!(line(cx) > down + 10, "and another");
    cx.simulate_keystrokes("pageup pageup");
    assert_eq!(line(cx), 0, "back to the top");
    cx.simulate_keystrokes("shift-pagedown");
    let sel = view.read_with(cx, |v, _| v.editor.sel);
    assert_eq!(sel.anchor, 0);
    assert!(sel.head > 0);
    let end = text.len();
    view.update(cx, |v, cx| {
        v.editor.set_selection(Selection::caret(end - 3));
        cx.notify();
    });
    cx.simulate_keystrokes("pagedown");
    assert_eq!(head(&view, cx), end, "the last page goes to the end");
}

#[test]
fn backspace_at_the_start_of_a_quote_unwraps_it_on_the_page() {
    let text = "Before\n\n#+begin_quote\nQuoted\n#+end_quote\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, text);
    caret(&view, cx, text.find("Quoted").unwrap());
    cx.simulate_keystrokes("backspace");
    assert_eq!(org(&view, cx), "Before\n\nQuoted\n");
    assert_eq!(head(&view, cx), "Before\n\n".len());
}

#[test]
fn on_macos_an_option_chord_types_its_character_and_ctrl_runs_the_command() {
    let mut cx = app();
    let (view, cx) = common::open_with(&mut cx, "* Plan\n", true);
    caret(&view, cx, 2);
    let option_s = gpui::Keystroke {
        modifiers: gpui::Modifiers {
            alt: true,
            ..Default::default()
        },
        key: "s".into(),
        key_char: Some("ß".into()),
    };
    cx.update(|window, cx| window.dispatch_keystroke(option_s, cx));
    cx.run_until_parked();
    assert!(!picking(&view, cx), "Option+S opens no picker");
    assert_eq!(org(&view, cx), "* ßPlan\n", "Option+S types ß");
    cx.simulate_keystrokes("ctrl-s");
    assert!(picking(&view, cx), "Ctrl+S opens the picker");
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("ctrl-t");
    assert_eq!(org(&view, cx), "* TODO ßPlan\n");
}

#[test]
fn the_state_key_from_a_task_body_keeps_the_caret_in_the_body() {
    let text = "* DONE a\nCLOSED: [2026-11-01 Sun 10:00]\nbody\n* b\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, text);
    caret(&view, cx, text.find("body").unwrap());
    for n in 0..4 {
        cx.simulate_keystrokes("alt-t");
        let now = org(&view, cx);
        assert_eq!(
            head(&view, cx),
            now.find("body").unwrap(),
            "after {} keys: {now:?}",
            n + 1
        );
    }
    assert_eq!(org(&view, cx), "* a\nbody\n* b\n");
}

#[test]
fn a_priority_key_after_any_other_input_starts_from_the_default() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "* Plan\n");
    caret(&view, cx, 2);
    cx.simulate_keystrokes("alt-p alt-p alt-p");
    assert_eq!(org(&view, cx), "* Plan\n", "B, A, then none");
    cx.simulate_keystrokes("alt-d escape");
    assert_eq!(org(&view, cx), "* Plan\n", "the picker opened and closed");
    cx.simulate_keystrokes("alt-p");
    assert_eq!(
        org(&view, cx),
        "* [#B] Plan\n",
        "the default, not the lowest"
    );
    cx.simulate_keystrokes("alt-p alt-p alt-p");
    assert_eq!(
        org(&view, cx),
        "* [#C] Plan\n",
        "pressed again from none: the lowest"
    );
    cx.simulate_keystrokes("alt-p alt-p alt-p");
    cx.simulate_keystrokes("right left");
    cx.simulate_keystrokes("alt-p");
    assert_eq!(
        org(&view, cx),
        "* [#B] Plan\n",
        "keys between, though the caret is back"
    );
}

#[test]
fn date_keys_on_a_blank_line_below_a_heading_insert_a_date_there() {
    let text = "* Plan\n\n";
    let blank = "* Plan\n".len();
    let mut cx = app();
    let (view, cx) = open(&mut cx, text);
    caret(&view, cx, blank);
    cx.simulate_keystrokes("alt-s");
    assert!(picking(&view, cx));
    click(cx, "date-done");
    let after = org(&view, cx);
    assert!(after.starts_with("* Plan\n<20"), "{after:?}");
    assert!(!after.contains("SCHEDULED"), "{after:?}");
}
