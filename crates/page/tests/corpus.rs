//! Real notes keep their exact text through an edit, undo, and copy on the page.
mod common;
use common::{app, open_text};

#[test]
#[ignore = "real notes; make corpus"]
fn corpus_text_source_survives_a_page_edit() {
    for (i, note) in testkit::notes().iter().enumerate() {
        let src = &note.text;
        let mut cx = app();
        let (view, cx) = open_text(&mut cx, src);
        cx.simulate_keystrokes("ctrl-end");
        cx.simulate_input("x");
        assert!(
            view.read_with(cx, |v, _| v.text() == format!("{src}x")),
            "note {} changed outside the edit",
            i + 1
        );
        cx.simulate_keystrokes("ctrl-z");
        assert!(
            view.read_with(cx, |v, _| v.text() == src),
            "note {} did not survive undo",
            i + 1
        );
        if src.is_empty() {
            continue;
        }
        cx.simulate_keystrokes("ctrl-a ctrl-c");
        let copy = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
        assert!(
            copy.as_deref() == Some(src.as_str()),
            "note {} did not survive copy",
            i + 1
        );
    }
}
