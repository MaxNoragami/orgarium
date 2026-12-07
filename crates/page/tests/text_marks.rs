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
fn typing_at_a_marks_outer_edge_stays_inside() {
    for (key, d) in MARKS {
        let org = format!("A {d}bold{d} word\n");
        let mut cx = app();
        let (view, cx) = open(&mut cx, &org);
        put_caret(&view, cx, 8);
        cx.simulate_input("er");
        assert_eq!(text(&view, cx), format!("A {d}bolder{d} word\n"), "{key}");
        assert_eq!(
            drawn(&view, cx, 0),
            "A bolder word",
            "{key}: still one mark"
        );
    }
}

#[test]
fn typing_at_both_outer_edges_extends_every_mark_kind_and_respects_borders() {
    for d in ['*', '/', '_', '+', '~', '='] {
        let org = format!("A {d}bold{d} word\n");
        let mut cx = app();
        let (view, cx) = open(&mut cx, &org);
        put_caret(&view, cx, 2);
        cx.simulate_input("un");
        assert_eq!(
            text(&view, cx),
            format!("A {d}unbold{d} word\n"),
            "{d} open"
        );
        let after = text(&view, cx).find(" word").unwrap();
        put_caret(&view, cx, after);
        cx.simulate_input("er");
        assert_eq!(
            text(&view, cx),
            format!("A {d}unbolder{d} word\n"),
            "{d} close"
        );
        assert_eq!(drawn(&view, cx, 0), "A unbolder word", "{d}: one mark");

        let end = text(&view, cx).find(" word").unwrap();
        put_caret(&view, cx, end);
        cx.simulate_input(".");
        assert_eq!(
            text(&view, cx),
            format!("A {d}unbolder{d}. word\n"),
            "{d}: closing punctuation stays outside"
        );
        assert_eq!(drawn(&view, cx, 0), "A unbolder. word", "{d}: kept valid");

        put_caret(&view, cx, 2);
        cx.simulate_input("(");
        assert_eq!(
            text(&view, cx),
            format!("A ({d}unbolder{d}. word\n"),
            "{d}: opening punctuation stays outside"
        );
        assert_eq!(drawn(&view, cx, 0), "A (unbolder. word", "{d}: kept valid");
    }
}

#[test]
fn deleting_the_last_character_inside_a_mark_removes_its_delimiters() {
    for d in ['*', '/', '_', '+', '~', '='] {
        let org = format!("A {d}x{d} word\n");
        let mut cx = app();
        let (view, cx) = open(&mut cx, &org);
        put_caret(&view, cx, 4);
        cx.simulate_keystrokes("backspace");
        assert_eq!(text(&view, cx), "A  word\n", "{d} backspace");
        cx.simulate_keystrokes("ctrl-z");
        assert_eq!(text(&view, cx), org, "{d} undo restores mark");
        put_caret(&view, cx, 3);
        cx.simulate_keystrokes("delete");
        assert_eq!(text(&view, cx), "A  word\n", "{d} forward delete");
    }
    for (key, _) in MARKS {
        let mut cx = app();
        let (view, cx) = open(&mut cx, "Say \n");
        put_caret(&view, cx, 4);
        cx.simulate_keystrokes(key);
        cx.simulate_keystrokes("backspace");
        assert_eq!(text(&view, cx), "Say \n", "{key} empty pair backspace");
        cx.simulate_keystrokes(key);
        cx.simulate_input("a");
        cx.simulate_keystrokes("backspace");
        assert_eq!(
            text(&view, cx),
            "Say \n",
            "{key} empty pair filled then emptied"
        );
    }
}

#[test]
fn two_presses_at_the_caret_give_the_text_back_anywhere_on_a_line() {
    for (key, d) in MARKS {
        let places = [
            (
                " word\n".to_owned(),
                0,
                "before a space at the line's start",
            ),
            ("\tword\n".to_owned(), 0, "before a tab at the line's start"),
            ("word\n".to_owned(), 0, "at the line's start"),
            ("word\n".to_owned(), 2, "mid-word"),
            ("Say   word\n".to_owned(), 4, "after spaces"),
            ("a\n\nb\n".to_owned(), 2, "on an empty line"),
            ("** Two\n".to_owned(), 1, "between a heading's stars"),
            (format!("ab{d}\n"), 3, "after a delimiter"),
            (format!("a{d}{d}b\n"), 2, "between a pair it did not make"),
        ];
        for (org, at, what) in places {
            let org = org.as_str();
            let mut cx = app();
            let (view, cx) = open(&mut cx, org);
            put_caret(&view, cx, at);
            cx.simulate_keystrokes(key);
            let once = text(&view, cx);
            let pair = format!("{}{d}{d}{}", &org[..at], &org[at..]);
            let heading = d == '*' && org[at..].trim_start_matches('*').starts_with(' ');
            let heading = heading && org[..at].chars().all(|c| c == '*');
            if heading {
                assert_eq!(
                    once, org,
                    "{key} {what}: makes no heading and takes no star"
                );
            } else {
                assert_eq!(once, pair, "{key} {what}: a pair at the caret");
            }
            cx.simulate_keystrokes(key);
            assert_eq!(
                text(&view, cx),
                org,
                "{key} {what}: twice gives the text back"
            );
            assert_eq!(
                view.read_with(cx, |v, _| v.editor.sel.head),
                at,
                "{key} {what}"
            );
        }
    }
}
