//! Ctrl+B, Ctrl+I, Ctrl+U, and Ctrl+E toggle bold, italic, underline, and code on the selection or at the caret, from the keys on the page, each as one undo step; typing at a mark's inner edge stays inside it. Typing at outer edges and deleting a mark's last character are held in `org_text`'s marks tests.
mod common;
use common::{app, open, put_caret, reload};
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
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    for (key, d) in MARKS {
        reload(&view, cx, org);
        put_caret(&view, cx, org.find("bold").unwrap());
        cx.simulate_keystrokes("shift-right shift-right shift-right shift-right");
        assert_eq!(selected(&view, cx), "bold");
        cx.simulate_keystrokes(key);
        let marked = format!("Make it {d}bold{d} now\n");
        assert_eq!(text(&view, cx), marked, "{key}");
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
        assert_eq!(text(&view, cx), marked);
        let shown = drawn(&view, cx, 0);
        assert_eq!(shown, "Make it bold now", "{key}: Org reads a mark");
    }
}

#[test]
fn at_the_caret_each_key_starts_a_mark_that_typing_fills_and_again_takes_it_back() {
    let org = "Say \n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    for (key, d) in MARKS {
        reload(&view, cx, org);
        put_caret(&view, cx, 4);
        cx.simulate_keystrokes(key);
        let pair = format!("Say {d}{d}\n");
        assert_eq!(text(&view, cx), pair, "{key} at the caret");
        cx.simulate_keystrokes(key);
        let back = text(&view, cx);
        assert_eq!(back, org, "{key} again on the empty mark takes it back");
        assert_eq!(view.read_with(cx, |v, _| v.editor.sel.head), 4);
        cx.simulate_keystrokes(key);
        cx.simulate_input("hi");
        let filled = format!("Say {d}hi{d}\n");
        assert_eq!(text(&view, cx), filled, "{key}: typing fills it");
        assert_eq!(drawn(&view, cx, 0), "Say hi", "{key}: Org reads a mark");
    }
}

#[test]
fn typing_at_a_marks_inner_edges_stays_inside() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "");
    for (key, d) in MARKS {
        let org = format!("A {d}bold{d} word\n");
        reload(&view, cx, &org);
        put_caret(&view, cx, 3);
        cx.simulate_input("x");
        put_caret(&view, cx, 8);
        cx.simulate_input("er");
        assert_eq!(text(&view, cx), format!("A {d}xbolder{d} word\n"), "{key}");
        let shown = drawn(&view, cx, 0);
        assert_eq!(shown, "A xbolder word", "{key}: still one mark");
    }
}

/// The places a mark key is pressed twice at the caret, for delimiter `d`: the note, the offset, and what the place is.
fn places(d: char) -> [(String, usize, &'static str); 9] {
    [
        (" word\n".into(), 0, "before a space at the line's start"),
        ("\tword\n".into(), 0, "before a tab at the line's start"),
        ("word\n".into(), 0, "at the line's start"),
        ("word\n".into(), 2, "mid-word"),
        ("Say   word\n".into(), 4, "after spaces"),
        ("a\n\nb\n".into(), 2, "on an empty line"),
        ("** Two\n".into(), 1, "between a heading's stars"),
        (format!("ab{d}\n"), 3, "after a delimiter"),
        (format!("a{d}{d}b\n"), 2, "between a pair it did not make"),
    ]
}

#[test]
fn two_presses_at_the_caret_give_the_text_back_anywhere_on_a_line() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "");
    for (key, d) in MARKS {
        for (org, at, what) in places(d) {
            let org = org.as_str();
            reload(&view, cx, org);
            put_caret(&view, cx, at);
            cx.simulate_keystrokes(key);
            let once = text(&view, cx);
            let pair = format!("{}{d}{d}{}", &org[..at], &org[at..]);
            let heading = d == '*' && org[at..].trim_start_matches('*').starts_with(' ');
            let heading = heading && org[..at].chars().all(|c| c == '*');
            if heading {
                let why = format!("{key} {what}: makes no heading and takes no star");
                assert_eq!(once, org, "{why}");
            } else {
                assert_eq!(once, pair, "{key} {what}: a pair at the caret");
            }
            cx.simulate_keystrokes(key);
            let back = text(&view, cx);
            assert_eq!(back, org, "{key} {what}: twice gives the text back");
            let head = view.read_with(cx, |v, _| v.editor.sel.head);
            assert_eq!(head, at, "{key} {what}");
        }
    }
}
