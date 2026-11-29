//! A list item's bullet, number or checkbox and a heading's glyph are
//! one decoration: the page shows either the marker in the margin or
//! its text, never both and never neither, wherever the caret is.
mod common;
use common::{app, open_text};
use gpui::{Entity, Modifiers, MouseButton, Pixels, VisualTestContext, px};
use note_page::text::TextPage;
use org_text::Selection;

/// Each line's marker as written, and the margin marker it draws.
const LINES: &[(&str, &str, &str)] = &[
    ("- plain start", "- ", "bullet 0"),
    ("- *bold* start", "- ", "bullet 0"),
    ("- /italic/ start", "- ", "bullet 0"),
    ("- [[https://example.org][link]] start", "- ", "bullet 0"),
    ("+ *plus* start", "+ ", "bullet 0"),
    ("1. *bold* one", "1. ", "1."),
    ("3) /italic/ three", "3) ", "3)"),
    ("10. [[https://example.org][link]] ten", "10. ", "10."),
    ("- [ ] *bold* open", "- [ ] ", "check  "),
    ("- [X] done", "- [X] ", "check X"),
    ("  - *nested* start", "  - ", "bullet 1"),
    ("* *Bold* heading", "* ", "heading 1"),
    ("** /Italic/ heading", "** ", "heading 2"),
];

fn note() -> String {
    let mut org = String::from("- outer\n");
    for (line, _, _) in LINES {
        org.push_str(line);
        org.push('\n');
    }
    org + "\nEnd.\n"
}

fn caret(view: &Entity<TextPage>, cx: &mut VisualTestContext, at: usize) {
    view.update(cx, |v, cx| {
        v.editor.set_selection(Selection::caret(at));
        cx.notify();
    });
    cx.run_until_parked();
}

/// Drag from text offset `from` to `to` with the mouse.
fn drag(view: &Entity<TextPage>, cx: &mut VisualTestContext, from: usize, to: usize) {
    let (a, b) = view.read_with(cx, |v, _| {
        (v.point_of(from).unwrap(), v.point_of(to).unwrap())
    });
    cx.simulate_mouse_down(a, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(b, Some(MouseButton::Left), Modifiers::none());
    cx.simulate_mouse_up(b, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

/// The line at `start` shows exactly one marker, and the right one.
fn one_marker(
    view: &Entity<TextPage>,
    cx: &mut VisualTestContext,
    start: usize,
    n: usize,
    how: &str,
) {
    let (line, marker, name) = LINES[n];
    let (shown, margin) = view.read_with(cx, |v, _| (v.shown_at(start), v.margin_marker(start)));
    let as_text = shown.starts_with(marker);
    match &margin {
        Some((drawn, _)) => {
            assert!(
                !as_text,
                "{line:?} {how}: both {drawn:?} and the text {shown:?}"
            );
            assert_eq!(drawn, name, "{line:?} {how}");
        }
        None => assert!(as_text, "{line:?} {how}: no marker at all, shown {shown:?}"),
    }
}

#[test]
fn every_marker_shows_once_wherever_the_caret_is() {
    let org = note();
    let mut cx = app();
    let (view, cx) = open_text(&mut cx, &org);
    for (n, (line, marker, _)) in LINES.iter().enumerate() {
        let start = org.find(&format!("\n{line}\n")).unwrap() + 1;
        let text = start + marker.len();
        caret(&view, cx, org.len());
        one_marker(&view, cx, start, n, "with the caret away");
        caret(&view, cx, start);
        one_marker(&view, cx, start, n, "with the caret at the line's start");
        caret(&view, cx, text);
        one_marker(&view, cx, start, n, "with the caret at the text's start");
        caret(&view, cx, text + 3);
        one_marker(&view, cx, start, n, "with the caret in the first word");
        drag(&view, cx, start, text + 3);
        one_marker(&view, cx, start, n, "with the marker selected");
        cx.simulate_keystrokes("home");
        one_marker(&view, cx, start, n, "after Home");
    }
}

#[test]
fn a_nested_bullet_keeps_the_same_gap_to_its_text_at_every_depth() {
    let org = "- one\n  - two\n    - three\n      - four\n\nEnd.\n";
    let mut cx = app();
    let (view, cx) = open_text(&mut cx, org);
    caret(&view, cx, org.len());
    let gaps: Vec<Pixels> = ["one", "two", "three", "four"]
        .iter()
        .map(|w| {
            let at = org.find(w).unwrap();
            view.read_with(cx, |v, _| {
                let (_, c) = v.margin_marker(at).expect("a bullet");
                v.point_of(at).unwrap().x - c.x
            })
        })
        .collect();
    for g in &gaps {
        assert!((*g - gaps[0]).abs() < px(0.5), "gaps {gaps:?}");
    }
}

#[test]
fn a_revealed_marker_hangs_left_so_the_text_stays() {
    let org = "- [ ] *bold* box\n1. one\n\nEnd.\n";
    let mut cx = app();
    let (view, cx) = open_text(&mut cx, org);
    for (line, marker) in [(0, "- [ ] "), (org.find("1.").unwrap(), "1. ")] {
        let text = line + marker.len();
        caret(&view, cx, org.len());
        let away = view.read_with(cx, |v, _| v.point_of(text).unwrap());
        caret(&view, cx, text);
        let open = view.read_with(cx, |v, _| (v.shown_at(line), v.point_of(text).unwrap()));
        assert!(open.0.starts_with(marker), "the marker opens: {open:?}");
        assert_eq!(open.1, away, "{marker:?} opens without moving the text");
    }
}

#[test]
fn a_bullet_takes_its_shape_from_the_items_that_hold_it_however_indented() {
    let org = "- one\n\t- two\n\t\t- three\n\nEnd.\n";
    let mut cx = app();
    let (view, cx) = open_text(&mut cx, org);
    caret(&view, cx, org.len());
    for (word, shape) in [
        ("one", "bullet 0"),
        ("two", "bullet 1"),
        ("three", "bullet 2"),
    ] {
        let at = org.find(word).unwrap();
        let drawn = view
            .read_with(cx, |v, _| v.margin_marker(at))
            .map(|(n, _)| n);
        assert_eq!(drawn.as_deref(), Some(shape), "{word}");
    }
}

#[test]
fn a_settings_key_is_a_label_in_the_key_column_until_the_caret_comes() {
    let org = "#+author: me\n\nEnd.\n";
    let mut cx = app();
    let (view, cx) = open_text(&mut cx, org);
    view.update(cx, |v, cx| {
        v.record_chips();
        cx.notify();
    });
    caret(&view, cx, org.len());
    let labels = |cx: &mut VisualTestContext| {
        view.read_with(cx, |v, _| {
            v.chips_painted()
                .iter()
                .map(|c| c.0.to_string())
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(labels(cx), ["author"]);
    assert_eq!(view.read_with(cx, |v, _| v.shown_at(0)), "me");
    caret(&view, cx, 3);
    assert!(labels(cx).is_empty(), "the key shows as its text instead");
    assert_eq!(view.read_with(cx, |v, _| v.shown_at(0)), "#+author: me");
}
