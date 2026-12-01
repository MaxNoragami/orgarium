//! The page on the text core, held to the UI rules: every row reached by
//! the arrows and by a click, every element entered.
mod common;
use common::{app, open};
use gpui::{Modifiers, MouseButton, px};
use note_page::chips;
use org_text::Selection;

const NOTE: &str = "#+title: Trip\n#+author: me\n\n* TODO [#A] Pack the boat :travel:outdoor:\nDEADLINE: <2026-12-04 Fri 09:00>\nMeet at the *boathouse* on <2026-11-28 Sat>, and read the long paragraph that wraps over more than one row of the column when it is laid out.\n\n- [ ] paddles\n- rope\n\n#+begin_quote\nNot all who wander are lost.\n#+end_quote\n\n#+begin_src python\nprint(\"hi\")\n#+end_src\n";

#[test]
fn down_and_up_visit_every_row() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, NOTE);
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
    let (view, cx) = open(&mut cx, NOTE);
    let rows = view.read_with(cx, |v, _| v.rows().len());
    for n in 0..rows {
        for x in [px(-32.), px(230.), px(600.)] {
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
    let (view, cx) = open(&mut cx, "* TODO [#A] Pack\n");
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
fn a_state_menu_edits_org_without_moving_the_rows_when_opened() {
    let mut cx = app();
    let org = "* NEXT Pack\n\nBody\n#+TODO: NEXT | DONE\n";
    let (view, cx) = open(&mut cx, org);
    cx.simulate_keystrokes("end");
    let (p, rows) = view.read_with(cx, |v, _| (v.row_point(0, px(14.)).unwrap(), v.rows()));
    cx.simulate_click(p, Modifiers::none());
    assert_eq!(view.read_with(cx, |v, _| v.rows()), rows);
    assert_eq!(view.read_with(cx, |v, _| v.text().to_owned()), org);
    cx.simulate_keystrokes("escape");
    assert_eq!(view.read_with(cx, |v, _| v.text().to_owned()), org);
    cx.simulate_click(p, Modifiers::none());
    cx.simulate_keystrokes("down enter");
    let text = view.read_with(cx, |v, _| v.text().to_owned());
    assert!(text.starts_with("* DONE Pack\nCLOSED: ["), "{text}");
    assert!(text.ends_with("\n\nBody\n#+TODO: NEXT | DONE\n"), "{text}");
}

#[test]
fn the_priority_menu_respects_the_notes_priority_range() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "* [#C] Pack\n\n#+PRIORITIES: A D B\n");
    cx.simulate_keystrokes("end");
    let p = view.read_with(cx, |v, _| v.row_point(0, px(10.)).unwrap());
    cx.simulate_click(p, Modifiers::none());
    cx.simulate_keystrokes("down enter");
    assert_eq!(
        view.read_with(cx, |v, _| v.text().to_owned()),
        "* [#D] Pack\n\n#+PRIORITIES: A D B\n"
    );
}

#[test]
fn date_pills_write_back_to_their_org_ranges() {
    for (org, prefix) in [
        (
            "* Plan\nDEADLINE: <2026-11-28 Sat>\nBody\n",
            "* Plan\nDEADLINE: ",
        ),
        ("Meet <2026-11-28 Sat> here.\n", "Meet "),
    ] {
        let mut cx = app();
        let (view, cx) = open(&mut cx, org);
        let (p, rows) = view.read_with(cx, |v, _| {
            let at = v.point_of(prefix.len()).unwrap();
            (gpui::point(at.x + px(8.), at.y), v.rows())
        });
        cx.simulate_click(p, Modifiers::none());
        assert_eq!(view.read_with(cx, |v, _| v.rows()), rows);
        let texts = view.read_with(cx, |v, _| v.row_texts().join("\n"));
        assert!(
            texts.contains("<2026-11-28 Sat>"),
            "the pill opens: {texts}"
        );
        cx.simulate_keystrokes("right escape");
        assert_eq!(view.read_with(cx, |v, _| v.text().to_owned()), org);
        view.update(cx, |v, cx| v.set_caret(org.len(), cx));
        cx.run_until_parked();
        cx.simulate_click(p, Modifiers::none());
        cx.simulate_keystrokes("right enter");
        assert_eq!(
            view.read_with(cx, |v, _| v.text().to_owned()),
            org.replace("2026-11-28 Sat", "2026-11-29 Sun")
        );
    }
}

#[test]
fn repeated_presses_keep_a_revealed_source_fence_open() {
    let mut cx = app();
    let org = "Intro\n\n#+begin_src python\nx = 1\n#+end_src\n";
    let (view, cx) = open(&mut cx, org);
    let fence = org.find("#+begin").unwrap();
    let shown = |v: &note_page::TextPage| v.shown_at(fence);
    assert_eq!(view.read_with(cx, |v, _| shown(v)), "python\nx = 1\n");
    let label = view.read_with(cx, |v, _| v.point_of(fence).unwrap());
    cx.simulate_click(label, Modifiers::none());
    let open = "#+begin_src python\nx = 1\n";
    assert_eq!(view.read_with(cx, |v, _| shown(v)), open);

    let inside = org.find("src").unwrap() + 1;
    let p = view.read_with(cx, |v, _| v.point_of(inside).unwrap());
    for _ in 0..3 {
        cx.simulate_mouse_down(p, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |v, _| shown(v)), open, "mouse down");
        assert_eq!(
            view.read_with(cx, |v, _| v.editor.sel),
            Selection::caret(inside)
        );
        cx.simulate_mouse_up(p, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |v, _| shown(v)), open, "mouse up");
    }
    cx.simulate_keystrokes("ctrl-end");
    assert_eq!(view.read_with(cx, |v, _| shown(v)), "python\nx = 1\n");
}

#[test]
fn clicks_keep_source_revealed_on_the_same_org_line() {
    let org = "Start *bold* plain /italic/ end.\nNext line.\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    for (word, shown) in [
        ("bold", "Start *bold* plain italic end.\nNext line."),
        ("plain", "Start *bold* plain italic end.\nNext line."),
        ("italic", "Start bold plain /italic/ end.\nNext line."),
        ("end", "Start bold plain /italic/ end.\nNext line."),
        ("Next", "Start bold plain italic end.\nNext line."),
    ] {
        let at = org.find(word).unwrap() + 1;
        let p = view.read_with(cx, |v, _| v.point_of(at).unwrap());
        cx.simulate_click(p, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(
            view.read_with(cx, |v, _| v.editor.sel),
            Selection::caret(at),
            "clicking {word}"
        );
        assert_eq!(
            view.read_with(cx, |v, _| v.shown_at(0)),
            shown,
            "clicking {word}"
        );
    }
}

#[test]
fn dragging_selects_the_whole_title_as_it_reveals() {
    let org = "#+title: A whole title\n\nBody\n";
    let start = org.find("A whole").unwrap();
    let end = org.find('\n').unwrap();
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    cx.simulate_keystrokes("ctrl-end");
    assert_eq!(view.read_with(cx, |v, _| v.shown_at(0)), "A whole title");
    let from = view.read_with(cx, |v, _| v.point_of(start).unwrap());
    let none = Modifiers::none();
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.shown_at(0)), &org[..end]);
    let to = view.read_with(cx, |v, _| v.point_of(end).unwrap());
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    assert_eq!(view.read_with(cx, |v, _| v.editor.sel.range()), start..end);
    cx.simulate_input("A better name");
    assert_eq!(
        view.read_with(cx, |v, _| v.shown_at(0)),
        "#+title: A better name"
    );
    cx.simulate_keystrokes("ctrl-z ctrl-z ctrl-z");
    assert_eq!(view.read_with(cx, |v, _| v.shown_at(0)), &org[..end]);
}

#[test]
fn dragging_reveals_the_current_range_not_the_pointer_path() {
    let org = "Start *bold* and /italic/.\n\n#+begin_src python\nx = 1\n#+end_src\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    let anchor = 1;
    let fence = org.find("#+begin").unwrap();
    let from = view.read_with(cx, |v, _| v.point_of(anchor).unwrap());
    let none = Modifiers::none();
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    let bold = org.find("bold").unwrap() + 1;
    let body = org.find("x = 1").unwrap() + 1;
    for (head, shown, code) in [
        (
            body,
            "Start *bold* and /italic/.",
            "#+begin_src python\nx = 1\n",
        ),
        (bold, "Start *bold* and italic.", "python\nx = 1\n"),
        (anchor, "Start bold and italic.", "python\nx = 1\n"),
        (bold, "Start *bold* and italic.", "python\nx = 1\n"),
    ] {
        let p = view.read_with(cx, |v, _| v.point_of(head).unwrap());
        cx.simulate_mouse_move(p, MouseButton::Left, none);
        cx.run_until_parked();
        cx.simulate_mouse_move(p, MouseButton::Left, none);
        assert_eq!(
            view.read_with(cx, |v, _| v.editor.sel),
            Selection { anchor, head }
        );
        assert_eq!(view.read_with(cx, |v, _| v.shown_at(0)), shown);
        assert_eq!(view.read_with(cx, |v, _| v.shown_at(fence)), code);
    }
    let to = view.read_with(cx, |v, _| v.point_of(bold).unwrap());
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    assert_eq!(
        view.read_with(cx, |v, _| v.shown_at(0)),
        "Start *bold* and italic."
    );
    assert_eq!(
        view.read_with(cx, |v, _| v.shown_at(fence)),
        "python\nx = 1\n"
    );
    cx.simulate_keystrokes("ctrl-a");
    assert_eq!(
        view.read_with(cx, |v, _| v.editor.sel.range()),
        0..org.len()
    );
    assert_eq!(
        view.read_with(cx, |v, _| v.shown_at(0)),
        "Start bold and italic."
    );
    assert_eq!(
        view.read_with(cx, |v, _| v.shown_at(fence)),
        "python\nx = 1\n"
    );
}

#[test]
fn editing_before_a_block_keeps_its_source_hit_testing() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "First\n\nLater *bold* text.\n");
    let prefix = "Éxtra\n\n";
    view.update(cx, |v, cx| {
        v.editor.type_text(prefix);
        cx.notify();
    });
    for (keys, shift) in [
        (None, prefix.len()),
        (Some("ctrl-z"), 0),
        (Some("ctrl-y"), prefix.len()),
    ] {
        if let Some(keys) = keys {
            cx.simulate_keystrokes(keys);
        }
        cx.run_until_parked();
        let at = "First\n\nLater *b".len() + shift;
        let p = view.read_with(cx, |v, _| v.point_of(at).unwrap());
        cx.simulate_click(p, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(
            view.read_with(cx, |v, _| v.editor.sel),
            Selection::caret(at)
        );
        assert_eq!(
            view.read_with(cx, |v, _| v.shown_at(at)),
            "Later *bold* text.",
            "after {keys:?}"
        );
    }
}

#[test]
fn editing_todo_keywords_reshapes_a_heading_with_unchanged_source() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "#+TODO: NEXT | DONE\n\n* NEXT Fix it\n");
    let shown = |v: &note_page::TextPage| v.shown_at(v.text().find("* NEXT").unwrap());
    assert_eq!(view.read_with(cx, |v, _| shown(v)), "Fix it");
    view.update(cx, |v, _| {
        let start = v.text().find("NEXT").unwrap();
        v.editor.set_selection(Selection {
            anchor: start,
            head: start + 4,
        });
    });
    cx.simulate_input("WAIT");
    assert_eq!(view.read_with(cx, |v, _| shown(v)), "NEXT Fix it");
}

#[test]
fn removing_a_quote_repositions_its_unchanged_body() {
    let quote = "#+begin_quote\nBody\n#+end_quote\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, quote);
    let before = view.read_with(cx, |v, _| v.point_of(quote.find("Body").unwrap()).unwrap());
    let opener = "#+begin_quote\n";
    view.update(cx, |v, _| {
        v.editor.set_selection(Selection {
            anchor: 0,
            head: opener.len(),
        });
    });
    cx.simulate_keystrokes("backspace");
    let after = view.read_with(cx, |v, _| v.point_of(0).unwrap());
    assert!(after.x < before.x, "the body is no longer indented");
}

#[test]
fn a_blank_line_has_the_body_line_box() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "First\n\nSecond\n");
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
        let (view, cx) = open(&mut cx, original);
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

/// Which chips the last frame painted with the selection's tint.
fn tinted(
    view: &gpui::Entity<note_page::TextPage>,
    cx: &mut gpui::VisualTestContext,
) -> Vec<(String, bool)> {
    cx.run_until_parked();
    let painted = view.read_with(cx, |v, _| v.chips_painted().to_vec());
    assert!(!painted.is_empty(), "the chips were painted");
    painted
        .into_iter()
        .map(|(label, _, bg)| {
            let on = [
                chips::todo("TODO", false),
                chips::priority(org_model::Priority(b'A')),
                chips::neutral(),
            ]
            .iter()
            .any(|(_, base)| bg == chips::selected_bg(*base));
            (label.to_string(), on)
        })
        .collect()
}

#[test]
fn a_selection_paints_exactly_the_chips_it_takes_in() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, NOTE);
    let none = view.read_with(cx, |v, _| v.chips_painted().is_empty());
    assert!(none, "nothing is recorded until asked");
    view.update(cx, |v, cx| {
        v.record_chips();
        cx.notify();
    });
    assert!(
        tinted(&view, cx).iter().all(|(_, on)| !on),
        "nothing selected yet"
    );
    cx.simulate_keystrokes("ctrl-a");
    let all = tinted(&view, cx);
    for label in ["TODO", "A", "travel", "outdoor"] {
        assert!(all.contains(&(label.into(), true)), "{label} in {all:?}");
    }
    // Text typed above the heading moves it; its chips move with it.
    view.update(cx, |v, cx| {
        v.editor
            .set_selection(Selection::caret("#+title: Trip".len()));
        cx.notify();
    });
    cx.simulate_keystrokes("q w e r t y u i o p a s d f g h j k l z");
    let text = view.read_with(cx, |v, _| v.text().to_owned());
    let (from, to) = (text.find("TODO").unwrap(), text.find("Pack").unwrap() + 2);
    view.update(cx, |v, cx| {
        v.editor.set_selection(Selection {
            anchor: from,
            head: to,
        });
        cx.notify();
    });
    let some = tinted(&view, cx);
    let on: Vec<_> = some
        .iter()
        .filter(|(_, on)| *on)
        .map(|(l, _)| l.as_str())
        .collect();
    assert_eq!(on, ["TODO", "A"], "{some:?}");
}

#[test]
fn a_date_picker_closed_without_a_change_leaves_the_text_byte_for_byte() {
    let odd = [
        "Trip <2026-11-25 Wed>--<2026-11-20 Fri> here\n",
        "Trip <2026-11-20 Fri>--<2026-11-25 Wed +1w> here\n",
        "Gym <2026-11-20 Fri 10:00 .+2d/3d> here\n",
        "Due <2026-11-20 Fri --2d> here\n",
        "Due <2026-11-20 Mon -3d> here\n",
        "Call <2026-11-20  Fri   9:00> here\n",
        "* Plan\nDEADLINE: <2026-11-20 Mon 9:00 -3d>\n",
    ];
    for org in odd {
        for close in ["escape", "outside", "date-done", "enter"] {
            let mut cx = app();
            let (view, cx) = open(&mut cx, org);
            let at = org.find('<').unwrap();
            let p = view.read_with(cx, |v, _| v.point_of(at).unwrap());
            cx.simulate_click(gpui::point(p.x + px(8.), p.y), Modifiers::none());
            cx.run_until_parked();
            assert!(view.read_with(cx, |v, _| v.is_picking()), "{org}");
            match close {
                "escape" | "enter" => cx.simulate_keystrokes(close),
                "outside" => cx.simulate_click(gpui::point(px(850.), px(700.)), Modifiers::none()),
                name => {
                    let b = cx.update(|_, cx| ui_kit::Controls::get(cx, name)).unwrap();
                    cx.simulate_click(b.center(), Modifiers::none());
                }
            }
            cx.run_until_parked();
            assert!(
                !view.read_with(cx, |v, _| v.is_picking()),
                "{close} closes it"
            );
            let now = view.read_with(cx, |v, _| v.text().to_owned());
            assert_eq!(now, org, "closed by {close}");
        }
    }
}
