//! Real notes saved through the app come back byte for byte: saved with no edit, and saved again after an edit and its undo. Each note is written to a temporary folder first, so the corpus itself is never written; reports name notes by number only.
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
        cx.simulate_keystrokes(&cmd("s"));
        assert!(
            fs::read(&path).unwrap() == original,
            "note {n}: saved with no edit"
        );
        let src = &note.text;
        let mut mid = src.len() / 2;
        while !src.is_char_boundary(mid) {
            mid -= 1;
        }
        let page = shell.read_with(cx, |s, _| s.page.clone());
        page.update(cx, |p, cx| p.set_caret(mid, cx));
        cx.simulate_input("x");
        clock.advance_clock(Duration::from_millis(600));
        cx.run_until_parked();
        let edited = text(&shell, cx);
        assert!(edited != *src, "note {n}: the edit changed the text");
        assert!(
            fs::read(&path).unwrap() == edited.as_bytes(),
            "note {n}: the edit was saved"
        );
        cx.simulate_keystrokes(&cmd("z"));
        clock.advance_clock(Duration::from_millis(600));
        cx.run_until_parked();
        assert!(
            text(&shell, cx) == *src,
            "note {n}: undo gives the note back"
        );
        assert!(
            fs::read(&path).unwrap() == original,
            "note {n}: saved after the undo"
        );
        cx.simulate_keystrokes(&cmd("s"));
        assert!(
            fs::read(&path).unwrap() == original,
            "note {n}: saved again"
        );
    }
}
