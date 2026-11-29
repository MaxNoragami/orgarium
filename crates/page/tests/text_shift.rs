//! No layout shift: popovers move no block, and the caret moves only the
//! blocks it leaves and enters.
mod common;
use common::{app, open_text};
use gpui::{Entity, Modifiers, Pixels, Point, VisualTestContext, px};
use note_page::text::TextPage;
use org_text::Selection;

const NOTE: &str = "* TODO [#A] Pack the boat :travel:outdoor:\nDEADLINE: <2026-12-04 Fri 09:00>\nMeet at the *boathouse* on <2026-11-28 Sat>, and read the long paragraph that wraps over more than one row of the column when it is laid out.\n\n#+title: Trip\n#+author: me\n\n- [ ] paddles\n- rope with a /knot/\n\n#+begin_quote\nNot all who wander are lost.\n#+end_quote\n\n#+begin_src python\nprint(\"hi\")\n#+end_src\n\n** NEXT Second :later:\nSCHEDULED: <2026-12-01 Tue>\nLast line.\n";

type Boxes = Vec<(Pixels, Pixels)>;

fn boxes(view: &Entity<TextPage>, cx: &mut VisualTestContext) -> Boxes {
    view.read_with(cx, |v, _| v.block_boxes())
}

fn caret_block(view: &Entity<TextPage>, cx: &mut VisualTestContext) -> Option<usize> {
    view.read_with(cx, |v, _| v.editor.note.block_at(v.editor.sel.head))
}

fn pill(view: &Entity<TextPage>, cx: &mut VisualTestContext, prefix: &str) -> Point<Pixels> {
    view.read_with(cx, |v, _| {
        let at = v
            .point_of(NOTE.find(prefix).unwrap() + prefix.len())
            .unwrap();
        gpui::point(at.x + px(8.), at.y)
    })
}

/// Open each popover with the caret at `at`; no block moves.
fn open_each_popover(at: usize) {
    let mut cx = app();
    let (view, cx) = open_text(&mut cx, NOTE);
    view.update(cx, |v, cx| {
        v.editor.set_selection(Selection::caret(at));
        cx.notify();
    });
    cx.run_until_parked();
    let before = boxes(&view, cx);
    let rows = view.read_with(cx, |v, _| v.rows());
    let state = view.read_with(cx, |v, _| v.chip_point(0, 0).unwrap());
    let priority = view.read_with(cx, |v, _| v.chip_point(0, 1).unwrap());
    let opens = [
        ("state menu", state, "menu-TODO"),
        ("priority menu", priority, "menu-A"),
        (
            "planning picker",
            pill(&view, cx, "DEADLINE: "),
            "picker-date",
        ),
        (
            "date picker",
            pill(&view, cx, "boathouse* on "),
            "picker-date",
        ),
    ];
    for (name, p, control) in opens {
        cx.simulate_click(p, Modifiers::none());
        cx.run_until_parked();
        let shown = cx.update(|_, cx| ui_kit::Controls::get(cx, control));
        assert!(shown.is_some(), "{name} opens with the caret at {at}");
        let problems = common::control_problems(cx);
        assert!(problems.is_empty(), "{name}: {problems:#?}");
        assert_eq!(boxes(&view, cx), before, "{name} with the caret at {at}");
        assert_eq!(view.read_with(cx, |v, _| v.rows()), rows, "{name}");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(boxes(&view, cx), before, "{name} closed");
    }
    assert_eq!(view.read_with(cx, |v, _| v.text().to_owned()), NOTE);
}

#[test]
fn opening_a_menu_or_picker_moves_no_block() {
    open_each_popover(NOTE.len());
    open_each_popover(NOTE.find("Meet").unwrap() + 2);
    open_each_popover(NOTE.find("Last").unwrap());
}

/// Blocks other than those the caret left and entered keep their boxes.
fn assert_only_left_and_entered_move(keys: &str, steps: usize) {
    let mut cx = app();
    let (view, cx) = open_text(&mut cx, NOTE);
    cx.simulate_keystrokes("ctrl-home");
    let mut before = boxes(&view, cx);
    let mut from = caret_block(&view, cx);
    for _ in 0..steps {
        let head = view.read_with(cx, |v, _| v.editor.sel.head);
        cx.simulate_keystrokes(keys);
        let after = boxes(&view, cx);
        let to = caret_block(&view, cx);
        assert_eq!(after.len(), before.len());
        for (i, (a, b)) in before.iter().zip(&after).enumerate() {
            if Some(i) != from && Some(i) != to {
                assert_eq!(a, b, "{keys} from {head}: block {i} moved");
            }
        }
        (before, from) = (after, to);
    }
}

#[test]
fn right_moves_only_the_blocks_the_caret_leaves_and_enters() {
    assert_only_left_and_entered_move("right", NOTE.chars().count());
}

#[test]
fn down_moves_only_the_blocks_the_caret_leaves_and_enters() {
    assert_only_left_and_entered_move("down", 40);
}
