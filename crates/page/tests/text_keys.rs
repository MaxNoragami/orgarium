//! Keys on the text page as drawn: Home and End on wrapped rows, the column kept across Up and Down, the caret's blink, undo steps that follow words and pauses, and settings whose key opens in place.
mod common;
use common::{app, open};
use gpui::px;
use org_text::Selection;
use std::time::Duration;

#[test]
fn home_and_end_go_to_the_ends_of_the_row_as_drawn() {
    let org = format!("{}\n", ["wrapping words"; 40].join(" "));
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    let rows = view.read_with(cx, |v, _| v.rows().len());
    assert!(rows >= 4, "the paragraph wraps");
    let p = view.read_with(cx, |v, _| v.row_point(1, px(200.)).unwrap());
    cx.simulate_click(p, gpui::Modifiers::none());
    cx.simulate_keystrokes("end");
    let (row, end) = view.read_with(cx, |v, _| (v.caret_row(), v.editor.sel.head));
    assert_eq!(row, Some(1), "End stays on the row");
    assert!(end < org.len() - 1, "the row's end, not the line's");
    let right = view.read_with(cx, |v, _| v.row_point(1, px(10_000.)).unwrap());
    cx.simulate_keystrokes("home");
    let (row, start) = view.read_with(cx, |v, _| (v.caret_row(), v.editor.sel.head));
    assert_eq!(row, Some(1), "Home stays on the row");
    cx.simulate_keystrokes("shift-end");
    assert_eq!(
        view.read_with(cx, |v, _| v.editor.sel),
        Selection {
            anchor: start,
            head: end
        }
    );
    cx.simulate_keystrokes("end down up");
    assert_eq!(view.read_with(cx, |v, _| v.caret_row()), Some(1));
    cx.simulate_click(right, gpui::Modifiers::none());
    assert_eq!(
        view.read_with(cx, |v, _| (v.caret_row(), v.editor.sel.head)),
        (Some(1), end),
        "a click right of a wrapped row stays on it"
    );
}

#[test]
fn up_and_down_keep_the_column_across_a_short_row() {
    let org = "A long first line of text\nab\nAnother long line of text\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    let start = org.find("line").unwrap();
    view.update(cx, |v, cx| {
        v.editor.set_selection(Selection::caret(start));
        cx.notify();
    });
    cx.run_until_parked();
    let x = view.read_with(cx, |v, _| v.point_of(start).unwrap().x);
    cx.simulate_keystrokes("down");
    assert_eq!(
        view.read_with(cx, |v, _| v.editor.sel.head),
        org.find("\nAnother").unwrap()
    );
    cx.simulate_keystrokes("down");
    let head = view.read_with(cx, |v, _| v.editor.sel.head);
    let back = view.read_with(cx, |v, _| v.point_of(head).unwrap().x);
    assert!((back - x).abs() < px(6.), "{back:?} near {x:?}");
}

#[test]
fn the_caret_blinks_but_not_while_keys_are_pressed() {
    let mut cx = app();
    let clock = cx.executor();
    let (view, cx) = open(&mut cx, "Some text\n");
    let shown = |cx: &mut gpui::VisualTestContext| view.read_with(cx, |v, _| v.caret_visible());
    let wait = |cx: &mut gpui::VisualTestContext, ms| {
        clock.advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
    };
    assert!(shown(cx));
    wait(cx, 350);
    assert!(!shown(cx), "blinked off");
    wait(cx, 500);
    assert!(shown(cx), "and on");
    for keys in ["right", "a", "left", "b"] {
        cx.simulate_keystrokes(keys);
        assert!(shown(cx), "steady after {keys}");
        wait(cx, 200);
        assert!(shown(cx), "still steady after {keys}");
    }
    wait(cx, 150);
    assert!(!shown(cx), "blinking again once the keys stop");
}

#[test]
fn undo_takes_back_a_word_or_a_burst_of_typing_at_a_time() {
    let mut cx = app();
    let clock = cx.executor();
    let (view, cx) = open(&mut cx, "");
    let text = |cx: &mut gpui::VisualTestContext| view.read_with(cx, |v, _| v.text().to_owned());
    cx.simulate_input("hi you");
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(text(cx), "hi ");
    cx.simulate_input("there");
    clock.advance_clock(Duration::from_millis(1500));
    cx.simulate_input("s");
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(text(cx), "hi there", "a pause starts a new step");
    cx.simulate_keystrokes("backspace backspace backspace");
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(text(cx), "hi there", "Backspaces in a row are one step");
    cx.simulate_keystrokes("left left ctrl-z");
    assert_eq!(text(cx), "hi ", "a caret move keeps the steps apart");
}

#[test]
fn opening_the_settings_moves_no_value_and_only_the_title() {
    let org = "#+title: Trip\n#+author: me\n\nBody\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    let title = "#+title: ".len();
    let me = org.find("me").unwrap();
    let place = |cx: &mut gpui::VisualTestContext, caret| {
        view.update(cx, |v, cx| {
            v.editor.set_selection(Selection::caret(caret));
            cx.notify();
        });
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            let shown = (v.shown_at(0), v.shown_at(me));
            let at = (v.point_of(title).unwrap(), v.point_of(me).unwrap());
            (shown, at, v.block_boxes(), v.rows())
        })
    };
    let (away, (title_away, me_away), boxes, rows) = place(cx, org.len());
    assert_eq!(away, ("Trip".into(), "me".into()));
    for caret in [0, title + 2, me, me + 2] {
        let (open, (title_open, me_open), boxes_open, rows_open) = place(cx, caret);
        let want = ("#+title: Trip".to_owned(), "#+author: me".to_owned());
        assert_eq!(
            open, want,
            "the whole block opens with the caret at {caret}"
        );
        assert_eq!(me_open, me_away, "a setting's value stays put");
        assert_eq!(title_open.y, title_away.y, "the title keeps its row");
        assert!(
            title_open.x > title_away.x,
            "the title moves right of its key"
        );
        assert_eq!((boxes_open, rows_open), (boxes.clone(), rows.clone()));
    }
}
