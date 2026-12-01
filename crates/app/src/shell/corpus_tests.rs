//! Real notes saved through the app come back byte for byte after an edit and its undo, saved by Ctrl+S and by the pause in typing. Each save is seen to write: an edit saved changes the file at that moment, and saving its undo writes the note's own bytes back. Each note is written to a temporary folder first, so the corpus itself is never written; reports name notes by number only.
use super::tests::{app, cmd, open, real, text};
use std::{fs, time::Duration};

#[test]
#[ignore = "real notes; make corpus"]
fn corpus_notes_save_byte_for_byte() {
    for (i, note) in testkit::notes().iter().enumerate() {
        let n = i + 1;
        let dir = tempfile::tempdir().unwrap();
        let path = real(&dir).join("note.org");
        fs::write(&path, &note.text).unwrap();
        let original = fs::read(&path).unwrap();
        let mut app = app();
        let clock = app.executor();
        let (shell, cx) = open(&mut app, path.clone());
        let src = &note.text;
        let mut mid = src.len() / 2;
        while !src.is_char_boundary(mid) {
            mid -= 1;
        }
        let page = shell.read_with(cx, |s, _| s.page.clone());
        let file = || fs::read(&path).unwrap();
        for by_key in [true, false] {
            let how = if by_key { "Ctrl+S" } else { "the pause" };
            let save = |cx: &mut gpui::VisualTestContext| {
                if by_key {
                    cx.simulate_keystrokes(&cmd("s"));
                } else {
                    clock.advance_clock(Duration::from_millis(600));
                    cx.run_until_parked();
                }
            };
            page.update(cx, |p, cx| p.set_caret(mid, cx));
            cx.simulate_input("x");
            let edited = text(&shell, cx);
            assert!(edited != *src, "note {n}: the edit changed the text");
            assert!(file() == original, "note {n}: nothing written before {how}");
            save(cx);
            assert!(
                file() == edited.as_bytes(),
                "note {n}: {how} wrote the edit"
            );
            cx.simulate_keystrokes(&cmd("z"));
            assert!(
                text(&shell, cx) == *src,
                "note {n}: undo gives the note back"
            );
            assert!(
                file() == edited.as_bytes(),
                "note {n}: nothing written before {how}"
            );
            save(cx);
            assert!(
                file() == original,
                "note {n}: {how} wrote the note's own bytes back"
            );
        }
    }
}
