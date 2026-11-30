//! Byte-level rules for the source-first page.
mod common;
use common::{app, open};
use gpui::{Modifiers, px};
use org_text::Selection;

#[test]
fn copying_returns_exact_org_for_a_note_or_whole_blocks() {
    let heading = "* TODO [#A] Préparer :work:\nDEADLINE: <2026-11-28 Sat>\n\n";
    let org = format!("#+title: Test\n\n{heading}Read *this* on <2026-12-01 Tue>.");
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    cx.simulate_keystrokes("ctrl-a ctrl-c");
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
    assert_eq!(copied.as_deref(), Some(org.as_str()));

    let start = org.find("* TODO").unwrap();
    view.update(cx, |v, cx| {
        v.editor.set_selection(Selection {
            anchor: start,
            head: start + heading.len(),
        });
        cx.notify();
    });
    cx.simulate_keystrokes("ctrl-c");
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
    assert_eq!(copied.as_deref(), Some(heading));
}

#[test]
fn the_state_menu_choices_are_large_enough_and_do_not_overlap() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "* TODO Pack\n");
    cx.simulate_keystrokes("end");
    let p = view.read_with(cx, |v, _| v.row_point(0, px(12.)).unwrap());
    cx.simulate_click(p, Modifiers::none());
    let choices = cx.update(|_, cx| {
        ["menu-TODO", "menu-DONE", "menu-No state"].map(|id| {
            ui_kit::Controls::get(cx, id).unwrap_or_else(|| panic!("{id} must be on screen"))
        })
    });
    assert!(choices.iter().all(|r| r.size.height >= px(24.)));
    assert!(choices.windows(2).all(|r| r[0].bottom() <= r[1].top()));
}

#[test]
fn a_tag_chip_opens_its_source() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "* Plan :work:\n");
    cx.simulate_keystrokes("right right right");
    let p = view.read_with(cx, |v, _| {
        let at = v.point_of("* Plan ".len()).unwrap();
        gpui::point(at.x + px(18.), at.y)
    });
    cx.simulate_click(p, Modifiers::none());
    assert_eq!(view.read_with(cx, |v, _| v.shown_at(0)), "Plan :work:");
    assert_eq!(
        view.read_with(cx, |v, _| v.editor.sel),
        Selection::caret("* Plan :".len())
    );
}

#[test]
fn a_checkbox_writes_only_its_mark() {
    for (note, text, ticked) in [
        ("- [ ] pack\n", "pack", "- [X] pack\n"),
        ("1. [@5] [ ] Task\n", "Task", "1. [@5] [X] Task\n"),
        ("  - [X] done\n", "done", "  - [ ] done\n"),
    ] {
        let mut cx = app();
        let (view, cx) = open(&mut cx, note);
        // With the caret on the marker, the box shows as its text.
        cx.simulate_keystrokes("ctrl-end");
        let text_at = note.find(text).unwrap();
        let p = view.read_with(cx, |v, _| {
            let at = v.point_of(text_at).unwrap();
            gpui::point(at.x - px(14.), at.y)
        });
        cx.simulate_click(p, Modifiers::none());
        assert_eq!(view.read_with(cx, |v, _| v.text().to_owned()), ticked);
    }
}
