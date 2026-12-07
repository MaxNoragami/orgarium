//! The faint color is for decoration and disabled items only: no text the page or a control paints is set in it, in a note of every kind of block and with each popover open.
mod common;
use common::pick::{bounds, click};
use common::{app, open, put_caret};
use gpui::{Entity, Modifiers, VisualTestContext, px};
use note_page::{TextPage, style};

const NOTE: &str = "#+title: Inks\n#+author: Someone\n#+filetags: :a:b:\n\n\
* TODO [#A] Plan the [[id:x][trip]] :work:\nDEADLINE: <2026-11-28 Sat>\n:PROPERTIES:\n:ID: p\n:END:\n\
Read *bold*, /italic/, _under_, +strike+, ~code~, =verbatim= on <2026-12-01 Tue 10:00>.\n\n\
- [ ] pack\n- [X] go\n  1. first\n  2. second\n\n\
#+begin_quote\nA quote.\n#+begin_quote\nDeeper.\n#+end_quote\n#+end_quote\n\n\
#+begin_src sh\nls -la\n#+end_src\n\n| a | b |\n|---+---|\n| 1 | 2 |\n\n\
:LOGBOOK:\nCLOSED: [2026-11-01 Sun]\n:END:\n# a comment\n#+name: late\n** DONE Done :x:\n";

/// What is painted in the faint color in the last frame: page text, chip labels, and the text of controls and notes that are not disabled.
fn faint_text(view: &Entity<TextPage>, cx: &mut VisualTestContext) -> Vec<String> {
    cx.run_until_parked();
    let faint = style::faint();
    let mut out: Vec<String> = view.read_with(cx, |v, _| {
        let text = (v.text_painted().iter()).filter(|(_, c)| *c == faint);
        let chips = (v.chips_painted().iter()).filter(|(_, fg, _)| *fg == faint);
        text.map(|(t, _)| format!("text {t:?}"))
            .chain(chips.map(|(t, ..)| format!("chip {t:?}")))
            .collect()
    });
    let painted = view.read_with(cx, |v, _| v.text_painted().len());
    assert!(painted > 0, "the page painted text");
    cx.update(|_, cx| {
        let Some(c) = cx.try_global::<ui_kit::Controls>() else {
            return;
        };
        for (name, ink) in c.inks.iter().filter(|(_, ink)| **ink == faint) {
            let button = name.strip_suffix(" detail").unwrap_or(name);
            if !c.buttons.get(button).is_some_and(|b| b.disabled) {
                out.push(format!("control {name} in {ink:?}"));
            }
        }
    });
    out
}

fn check(view: &Entity<TextPage>, cx: &mut VisualTestContext, when: &str) {
    let faint = faint_text(view, cx);
    assert!(faint.is_empty(), "{when}: {faint:#?}");
}

#[test]
fn no_text_is_set_in_the_faint_color() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, NOTE);
    view.update(cx, |v, _| {
        v.record_text();
        v.record_chips();
    });
    put_caret(&view, cx, NOTE.len());
    check(&view, cx, "at rest");
    for needle in [
        "Inks", "TODO", "trip", ":ID:", "bold", "pack", "first", "Deeper", "ls -la",
    ] {
        put_caret(&view, cx, NOTE.find(needle).unwrap() + 1);
        check(&view, cx, &format!("with the caret in {needle:?}"));
    }
    cx.simulate_keystrokes("ctrl-a");
    check(&view, cx, "all selected");
}

#[test]
fn no_control_sets_its_text_in_the_faint_color() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, NOTE);
    view.update(cx, |v, _| v.record_text());
    let away = NOTE.find("pack").unwrap();
    put_caret(&view, cx, NOTE.find("trip").unwrap() + 1);
    let bar = bounds(cx, "link-open").expect("the link bar");
    assert!(bar.size.width > px(0.));
    check(&view, cx, "the link bar");
    cx.simulate_keystrokes("ctrl-k");
    check(&view, cx, "editing a link in place");
    cx.simulate_keystrokes("escape");
    put_caret(&view, cx, away);
    assert!(
        !view.read_with(cx, |v, _| v.has_overlay()),
        "no overlay open"
    );
    let date = NOTE.find("<2026-12-01").unwrap();
    let p = view.read_with(cx, |v, _| v.point_of(date + 3).unwrap());
    cx.simulate_click(p, Modifiers::none());
    assert!(common::pick::picking(&view, cx), "the picker opened");
    check(&view, cx, "the date picker");
    for tab in ["picker-time", "picker-repeat"] {
        click(cx, tab);
        check(&view, cx, tab);
    }
    click(cx, "kind");
    check(&view, cx, "the type list");
    cx.simulate_keystrokes("escape escape");
    let heading = NOTE.find("* TODO").unwrap();
    put_caret(&view, cx, heading + 8);
    let row = view.read_with(cx, |v, _| v.caret_row().unwrap());
    put_caret(&view, cx, away);
    let p = view.read_with(cx, |v, _| v.row_point(row, px(12.)).unwrap());
    cx.simulate_click(p, Modifiers::none());
    check(&view, cx, "the state menu");
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_down(p, gpui::MouseButton::Right, Modifiers::none());
    check(&view, cx, "the edit menu");
    cx.simulate_keystrokes("escape");
    let other = note_page::NoteRef {
        title: "Other".into(),
        target: "id:o".into(),
        detail: "notes/other".into(),
    };
    view.update(cx, |v, cx| v.set_notes(vec![other], cx));
    put_caret(&view, cx, NOTE.find("Read").unwrap());
    cx.simulate_input("[[Oth");
    check(&view, cx, "the link list");
    let detail = cx.update(|_, cx| {
        let c = cx.try_global::<ui_kit::Controls>().unwrap();
        c.inks.keys().any(|k| k.ends_with(" detail"))
    });
    assert!(
        detail,
        "a row's detail text was painted and its color recorded"
    );
}
