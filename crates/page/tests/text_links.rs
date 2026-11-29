mod common;
use common::{app, open_text};
use gpui::{Modifiers, px};
use note_page::{NoteRef, PageEvent};
use org_text::Selection;
use std::{cell::RefCell, rc::Rc};

#[test]
fn complete_an_org_link_and_cancel_a_second_query() {
    let mut cx = app();
    let (view, cx) = open_text(&mut cx, "\n\n");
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
        "see [[id:Cave][Cave]] and [[cal\n\n\n\n"
    );
}

#[test]
fn a_title_with_brackets_completes_to_one_link() {
    let mut cx = app();
    let (view, cx) = open_text(&mut cx, "\n");
    let note = |title: &str, target: &str| NoteRef {
        title: title.to_owned().into(),
        target: target.to_owned(),
        detail: "".into(),
    };
    view.update(cx, |v, cx| {
        let notes = vec![note("Plans [Q4]", "id:q4"), note("Plans", "file:a[1].org")];
        v.set_notes(notes, cx);
    });
    cx.simulate_input("[[plans");
    cx.simulate_keystrokes("enter");
    let text = view.read_with(cx, |v, _| v.text().to_owned());
    assert_eq!(text, "[[id:q4][Plans [Q4]\u{200B}]]\n");
    let link = view.read_with(cx, |v, _| v.editor.link_at(1).unwrap());
    assert_eq!(link.range, 0..text.len() - 1, "one link");
}

#[test]
fn edit_follow_and_remove_a_link_through_the_window() {
    let source = "Read the manual, please.\n";
    let mut cx = app();
    let (view, cx) = open_text(&mut cx, source);
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &PageEvent, _| match event {
            PageEvent::Open(target) => sink.borrow_mut().push(target.clone()),
            PageEvent::Changed(_) => sink.borrow_mut().push("changed".into()),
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
    cx.simulate_input("id:manual");
    cx.simulate_keystrokes("enter");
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
    cx.simulate_keystrokes("ctrl-k ctrl-a");
    cx.simulate_input("id:revised");
    cx.simulate_keystrokes("enter ctrl-enter ctrl-shift-k");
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
    let (view, cx) = open_text(&mut cx, source);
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
