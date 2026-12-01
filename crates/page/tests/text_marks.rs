//! Ctrl+B, Ctrl+I, Ctrl+U, and Ctrl+E toggle bold, italic, underline, and code on the selection or at the caret, from the keys on the page, each as one undo step; typing at a mark's edge stays inside it.
mod common;
use common::{app, open, put_caret};
use gpui::{Entity, VisualTestContext};
use note_page::TextPage;

const MARKS: [(&str, char); 4] = [
    ("ctrl-b", '*'),
    ("ctrl-i", '/'),
    ("ctrl-u", '_'),
    ("ctrl-e", '~'),
];

fn text(view: &Entity<TextPage>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |v, _| v.text().to_owned())
}

fn selected(view: &Entity<TextPage>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |v, _| v.text()[v.editor.sel.range()].to_owned())
}

/// The first row as drawn with the caret at the note's start, away from the mark.
fn drawn(view: &Entity<TextPage>, cx: &mut VisualTestContext, at: usize) -> String {
    put_caret(view, cx, at);
    view.read_with(cx, |v, _| v.row_texts()[0].clone())
}

#[test]
fn each_key_marks_the_selection_and_takes_the_mark_off_again() {
    let org = "Make it bold now\n";
    for (key, d) in MARKS {
        let mut cx = app();
        let (view, cx) = open(&mut cx, org);
        put_caret(&view, cx, org.find("bold").unwrap());
        cx.simulate_keystrokes("shift-right shift-right shift-right shift-right");
        assert_eq!(selected(&view, cx), "bold");
        cx.simulate_keystrokes(key);
        assert_eq!(
            text(&view, cx),
            format!("Make it {d}bold{d} now\n"),
            "{key}"
        );
        assert_eq!(selected(&view, cx), "bold", "{key} keeps the word selected");
        cx.simulate_keystrokes(key);
        assert_eq!(text(&view, cx), org, "{key} again takes the mark off");
        assert_eq!(selected(&view, cx), "bold");
        cx.simulate_keystrokes(key);
        cx.simulate_keystrokes("ctrl-z");
        assert_eq!(text(&view, cx), org, "{key} is one undo step");
        cx.simulate_keystrokes(&format!("ctrl-y {key}"));
        assert_eq!(text(&view, cx), org, "redo, then {key} off");
        cx.simulate_keystrokes("ctrl-z");
        assert_eq!(text(&view, cx), format!("Make it {d}bold{d} now\n"));
        assert_eq!(
            drawn(&view, cx, 0),
            "Make it bold now",
            "{key}: Org reads a mark"
        );
    }
}

#[test]
fn at_the_caret_each_key_starts_a_mark_that_typing_fills_and_again_takes_it_back() {
    let org = "Say \n";
    for (key, d) in MARKS {
        let mut cx = app();
        let (view, cx) = open(&mut cx, org);
        put_caret(&view, cx, 4);
        cx.simulate_keystrokes(key);
        assert_eq!(
            text(&view, cx),
            format!("Say {d}{d}\n"),
            "{key} at the caret"
        );
        cx.simulate_keystrokes(key);
        assert_eq!(
            text(&view, cx),
            org,
            "{key} again on the empty mark takes it back"
        );
        assert_eq!(view.read_with(cx, |v, _| v.editor.sel.head), 4);
        cx.simulate_keystrokes(key);
        cx.simulate_input("hi");
        assert_eq!(
            text(&view, cx),
            format!("Say {d}hi{d}\n"),
            "{key}: typing fills it"
        );
        assert_eq!(drawn(&view, cx, 0), "Say hi", "{key}: Org reads a mark");
    }
}

#[test]
fn typing_at_a_marks_inner_edges_stays_inside() {
    for (key, d) in MARKS {
        let org = format!("A {d}bold{d} word\n");
        let mut cx = app();
        let (view, cx) = open(&mut cx, &org);
        put_caret(&view, cx, 3);
        cx.simulate_input("x");
        put_caret(&view, cx, 8);
        cx.simulate_input("er");
        assert_eq!(text(&view, cx), format!("A {d}xbolder{d} word\n"), "{key}");
        assert_eq!(
            drawn(&view, cx, 0),
            "A xbolder word",
            "{key}: still one mark"
        );
    }
}

#[test]
#[ignore = "known gap in the roadmap: typing at the outer edge of a mark is not kept inside it"]
fn typing_at_a_marks_outer_edge_stays_inside() {
    for (key, d) in MARKS {
        let org = format!("A {d}bold{d} word\n");
        let mut cx = app();
        let (view, cx) = open(&mut cx, &org);
        put_caret(&view, cx, 8);
        cx.simulate_input("er");
        assert_eq!(text(&view, cx), format!("A {d}bolder{d} word\n"), "{key}");
    }
}
