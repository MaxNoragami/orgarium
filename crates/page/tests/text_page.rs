//! The page on the text core, held to the UI rules: every row reached by
//! the arrows and by a click, every element entered.
mod common;
use common::{app, open_text};
use gpui::{Modifiers, px};
use org_text::Selection;

const NOTE: &str = "#+title: Trip\n#+author: me\n\n* TODO [#A] Pack the boat :travel:outdoor:\nDEADLINE: <2026-12-04 Fri 09:00>\nMeet at the *boathouse* on <2026-11-28 Sat>, and read the long paragraph that wraps over more than one row of the column when it is laid out.\n\n- [ ] paddles\n- rope\n\n#+begin_quote\nNot all who wander are lost.\n#+end_quote\n\n#+begin_src python\nprint(\"hi\")\n#+end_src\n";

#[test]
fn down_and_up_visit_every_row() {
    let mut cx = app();
    let (view, cx) = open_text(&mut cx, NOTE);
    let rows = view.read_with(cx, |v, _| v.rows().len());
    let mut seen = vec![view.read_with(cx, |v, _| v.caret_row())];
    for _ in 0..rows * 2 {
        cx.simulate_keystrokes("down");
        seen.push(view.read_with(cx, |v, _| v.caret_row()));
    }
    let mut down: Vec<usize> = seen.iter().flatten().copied().collect();
    down.dedup();
    assert_eq!(down, (0..rows).collect::<Vec<_>>(), "Down, row by row");
    let mut back = Vec::new();
    for _ in 0..rows * 2 {
        cx.simulate_keystrokes("up");
        back.extend(view.read_with(cx, |v, _| v.caret_row()));
    }
    back.dedup();
    let up: Vec<usize> = (0..rows - 1).rev().collect();
    assert_eq!(back, up, "Up, row by row");
}

#[test]
fn a_click_on_any_row_lands_in_it() {
    let mut cx = app();
    let (view, cx) = open_text(&mut cx, NOTE);
    let rows = view.read_with(cx, |v, _| v.rows().len());
    for n in 0..rows {
        for x in [px(2.), px(120.), px(600.)] {
            let p = view.read_with(cx, |v, _| v.row_point(n, x)).expect("row");
            cx.simulate_click(p, Modifiers::none());
            cx.run_until_parked();
            let at = view.read_with(cx, |v, _| v.caret_row());
            assert_eq!(at, Some(n), "a click on row {n} at {x:?}");
        }
    }
}

#[test]
fn left_from_a_title_enters_its_state_and_priority() {
    let mut cx = app();
    let (view, cx) = open_text(&mut cx, "* TODO [#A] Pack\n");
    cx.simulate_keystrokes("end left left left left left");
    let shown = view.read_with(cx, |v, _| v.shown_at(0));
    assert_eq!(shown, "* TODO [#A] Pack", "the prefix shows as text");
    cx.simulate_keystrokes("left left left left left left left");
    let at = view.read_with(cx, |v, _| v.editor.sel.head);
    assert!(at < 8, "the caret went into the prefix: {at}");
    cx.simulate_keystrokes("end");
    let shown = view.read_with(cx, |v, _| v.shown_at(0));
    assert_eq!(shown, "Pack", "away from the prefix, chips again");
}

#[test]
fn a_blank_line_has_the_body_line_box() {
    let mut cx = app();
    let (view, cx) = open_text(&mut cx, "First\n\nSecond\n");
    let blank = "First\n".len();
    view.update(cx, |v, cx| {
        v.editor.set_selection(Selection::caret(blank));
        cx.notify();
    });
    cx.run_until_parked();
    let (blank_row, rows) = view.read_with(cx, |v, _| (v.caret_row().unwrap(), v.rows()));
    let body_row = blank_row - 1;
    assert_eq!(
        rows[blank_row].1, rows[body_row].1,
        "an empty body line uses the same line box as body text"
    );
}

#[test]
fn backspace_through_trailing_blank_lines() {
    for original in ["First\n\n\n\n", "* Heading\n\n\n", "\n\n\n", "First\n\n"] {
        let mut cx = app();
        let (view, cx) = open_text(&mut cx, original);
        cx.simulate_keystrokes("ctrl-end");
        for _ in 0..original.len() + 2 {
            cx.simulate_keystrokes("backspace");
            cx.run_until_parked();
            let (at, len) = view.read_with(cx, |v, _| (v.editor.sel.head, v.text().len()));
            assert!(at <= len, "caret past EOF after deleting from {original:?}");
        }
        assert_eq!(view.read_with(cx, |v, _| v.text().to_owned()), "");
    }
}
