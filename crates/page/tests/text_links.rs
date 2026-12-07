mod common;
use common::{app, open};
use gpui::{EntityInputHandler, Modifiers, px};
use note_page::{NoteRef, PageEvent};
use org_text::Selection;
use std::{cell::RefCell, rc::Rc};

#[test]
fn complete_an_org_link_and_cancel_a_second_query() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "\n\n");
    view.update(cx, |v, cx| {
        v.set_notes(
            ["Calendar", "Cave"]
                .into_iter()
                .map(|title| NoteRef {
                    title: title.into(),
                    target: format!("id:{title}"),
                    detail: "notes".into(),
                })
                .collect(),
            cx,
        );
    });
    cx.simulate_input("see [[ca");
    cx.simulate_keystrokes("down tab");
    cx.simulate_input(" and [[ca");
    cx.simulate_keystrokes("escape");
    cx.simulate_input("l");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        view.read_with(cx, |v, _| v.text().to_owned()),
        "see [[id:Cave][Cave]] and [[cal\n\n\n"
    );
}

#[test]
fn a_title_with_brackets_completes_to_one_link() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "\n");
    let note = |title: &str, target: &str| NoteRef {
        title: title.to_owned().into(),
        target: target.to_owned(),
        detail: "".into(),
    };
    view.update(cx, |v, cx| {
        let notes = vec![note("Plans [Q4]", "id:q4"), note("Plans", "file:a[1].org")];
        v.set_notes(notes, cx);
    });
    for (keys, written, target) in [
        ("down enter", "[[id:q4][Plans [Q4]\u{200B}]]\n", "id:q4"),
        ("enter", "[[file:a\\[1\\].org][Plans]]\n", "file:a[1].org"),
    ] {
        view.update(cx, |v, cx| {
            v.editor.set_selection(Selection {
                anchor: 0,
                head: v.text().len(),
            });
            v.editor.type_text("\n");
            v.set_caret(0, cx);
        });
        cx.simulate_input("[[plans");
        cx.simulate_keystrokes(keys);
        let text = view.read_with(cx, |v, _| v.text().to_owned());
        assert_eq!(text, written);
        let link = view.read_with(cx, |v, _| v.editor.link_at(1).unwrap());
        assert_eq!(link.range, 0..text.len() - 1, "one link");
        assert_eq!(link.target, target, "the target reads back");
    }
}

#[test]
fn edit_follow_and_remove_a_link_through_the_window() {
    let source = "Read the manual, please.\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, source);
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &PageEvent, _| match event {
            PageEvent::Open(target) => sink.borrow_mut().push(target.clone()),
            PageEvent::Changed(_) => {
                let mut log = sink.borrow_mut();
                if log.last().map(String::as_str) != Some("changed") {
                    log.push("changed".into());
                }
            }
            PageEvent::OverlayChanged(_) => {}
        })
        .detach();
    });
    view.update(cx, |v, cx| {
        v.editor.set_selection(Selection {
            anchor: 9,
            head: 15,
        });
        cx.notify();
    });
    cx.simulate_keystrokes("ctrl-k");
    assert_eq!(
        view.read_with(cx, |v, _| v.text().to_owned()),
        "Read the [[][manual]], please.\n"
    );
    cx.simulate_input("id:manual");
    let linked = "Read the [[id:manual][manual]], please.\n";
    assert_eq!(view.read_with(cx, |v, _| v.text().to_owned()), linked);
    let inside = linked.find("][manual").unwrap() + 4;
    view.update(cx, |v, cx| v.set_caret(inside, cx));
    let p = view.read_with(cx, |v, _| v.point_of(inside).unwrap());
    cx.simulate_click(gpui::point(p.x, p.y + px(200.)), Modifiers::control());
    assert_eq!(*events.borrow(), ["changed"]);
    view.update(cx, |v, cx| v.set_caret(inside, cx));
    cx.simulate_keystrokes("ctrl-enter");
    let point = view.read_with(cx, |v, _| v.point_of(inside).unwrap());
    cx.simulate_click(gpui::point(point.x + px(1.), point.y), Modifiers::control());
    cx.simulate_keystrokes("ctrl-k");
    assert_eq!(
        view.read_with(cx, |v, _| v.text()[v.editor.sel.range()].to_owned()),
        "id:manual"
    );
    cx.simulate_input("id:revised");
    cx.simulate_keystrokes("ctrl-enter ctrl-shift-k");
    assert_eq!(view.read_with(cx, |v, _| v.text().to_owned()), source);
    assert_eq!(
        *events.borrow(),
        [
            "changed",
            "id:manual",
            "id:manual",
            "changed",
            "id:revised",
            "changed"
        ]
    );
}

#[test]
fn no_link_completion_in_code() {
    let source = "#+begin_src text\n\n#+end_src\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, source);
    view.update(cx, |v, cx| {
        v.set_notes(
            vec![NoteRef {
                title: "Some note".into(),
                target: "id:note".into(),
                detail: "".into(),
            }],
            cx,
        );
        v.set_caret(source.find('\n').unwrap() + 1, cx);
    });
    cx.simulate_input("[[");
    cx.simulate_keystrokes("tab");
    assert_eq!(
        view.read_with(cx, |v, _| v.text().to_owned()),
        "#+begin_src text\n[[  \n#+end_src\n"
    );
}

#[test]
fn no_completion_while_composing_and_the_query_as_committed_after() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "\n");
    view.update(cx, |v, cx| {
        let cave = NoteRef {
            title: "Cave".into(),
            target: "id:cave".into(),
            detail: "".into(),
        };
        v.set_notes(vec![cave], cx);
    });
    let compose = |text: &'static str, cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| {
            view.update(cx, |v, cx| {
                v.replace_and_mark_text_in_range(None, text, Some(0..0), window, cx)
            })
        });
    };
    let completing =
        |cx: &mut gpui::VisualTestContext| view.read_with(cx, |v, _| v.is_completing());
    compose("ab[[c", cx);
    assert!(!completing(cx), "no completion over a composition");
    cx.simulate_keystrokes("tab");
    assert!(!view.read_with(cx, |v, _| v.text().contains("[[id:")));
    view.update(cx, |v, cx| v.set_caret(v.text().len() - 1, cx));
    compose("[[c", cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.replace_text_in_range(None, "[[ca", window, cx)
        })
    });
    assert!(completing(cx), "the committed query completes");
    cx.simulate_keystrokes("enter");
    let text = view.read_with(cx, |v, _| v.text().to_owned());
    assert!(text.ends_with("[[id:cave][Cave]]\n"), "{text:?}");
}

/// Scroll the page under the pointer by `dy`.
fn scroll(cx: &mut gpui::VisualTestContext, dy: f32) {
    let middle = gpui::point(px(450.), px(400.));
    cx.simulate_mouse_move(middle, None, Modifiers::none());
    cx.simulate_event(gpui::ScrollWheelEvent {
        position: middle,
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(dy))),
        ..Default::default()
    });
    cx.run_until_parked();
}

#[test]
fn ctrl_k_wraps_a_selection_opens_suggestions_and_keeps_the_label() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "Read the manual, please.\n");
    view.update(cx, |v, cx| {
        v.set_notes(
            [("Calendar", "id:cal"), ("Cave", "id:cave")]
                .into_iter()
                .map(|(title, target)| NoteRef {
                    title: title.into(),
                    target: target.into(),
                    detail: "notes".into(),
                })
                .collect(),
            cx,
        );
        v.select(
            Selection {
                anchor: 9,
                head: 15,
            },
            cx,
        );
    });
    cx.simulate_keystrokes("ctrl-k");
    assert_eq!(
        view.read_with(cx, |v, _| v.text().to_owned()),
        "Read the [[][manual]], please.\n"
    );
    assert!(view.read_with(cx, |v, _| v.is_completing()));
    cx.simulate_input("ca");
    cx.simulate_keystrokes("down enter");
    assert_eq!(
        view.read_with(cx, |v, _| v.text().to_owned()),
        "Read the [[id:cave][manual]], please.\n"
    );
    assert!(!view.read_with(cx, |v, _| v.is_completing()));

    // Ctrl+K on an existing link selects its target; Escape dismisses suggestions keeping edits.
    cx.simulate_keystrokes("ctrl-k");
    assert_eq!(
        view.read_with(cx, |v, _| v.text()[v.editor.sel.range()].to_owned()),
        "id:cave"
    );
    assert!(!view.read_with(cx, |v, _| v.is_completing()));
    cx.simulate_input("ca");
    assert!(view.read_with(cx, |v, _| v.is_completing()));
    cx.simulate_keystrokes("escape");
    assert!(!view.read_with(cx, |v, _| v.is_completing()));
    assert_eq!(
        view.read_with(cx, |v, _| v.text().to_owned()),
        "Read the [[ca][manual]], please.\n"
    );
}

#[test]
fn ctrl_k_with_empty_caret_inserts_brackets_and_completes_with_title() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "Here\n");
    view.update(cx, |v, cx| {
        v.set_notes(
            vec![NoteRef {
                title: "Cave".into(),
                target: "id:cave".into(),
                detail: "".into(),
            }],
            cx,
        );
        v.set_caret(2, cx);
    });
    cx.simulate_keystrokes("ctrl-k");
    assert_eq!(view.read_with(cx, |v, _| v.text().to_owned()), "He[[]]re\n");
    assert!(view.read_with(cx, |v, _| v.is_completing()));
    cx.simulate_input("ca");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        view.read_with(cx, |v, _| v.text().to_owned()),
        "He[[id:cave][Cave]]re\n"
    );
}

#[test]
fn completion_keys_wait_while_the_list_is_scrolled_away() {
    let mut cx = app();
    let source = format!("\n{}", "Line\n\n".repeat(200));
    let (view, cx) = open(&mut cx, &source);
    view.update(cx, |v, cx| {
        let cave = NoteRef {
            title: "Cave".into(),
            target: "id:cave".into(),
            detail: "".into(),
        };
        v.set_notes(vec![cave], cx);
        v.set_caret(0, cx);
    });
    cx.simulate_input("[[ca");
    scroll(cx, -3000.);
    cx.simulate_keystrokes("enter");
    let text = view.read_with(cx, |v, _| v.text().to_owned());
    assert!(
        text.starts_with("[[ca\n"),
        "Enter breaks the line: {:?}",
        &text[..12]
    );
}

#[test]
fn a_link_over_two_lines_is_one_link_the_caret_goes_through() {
    let source = "See [[https://a\n  b][the site]] here.\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, source);
    let link = view.read_with(cx, |v, _| v.editor.link_at(source.find("site").unwrap()));
    let link = link.expect("one link");
    assert_eq!(link.target, "https://a b");
    assert_eq!(&source[link.range], "[[https://a\n  b][the site]]");
    for _ in 0..source.len() {
        cx.simulate_keystrokes("right");
    }
    let caret = view.read_with(cx, |v, _| v.editor.sel.head);
    assert_eq!(caret, source.len());
    assert_eq!(view.read_with(cx, |v, _| v.text().to_owned()), source);
}
