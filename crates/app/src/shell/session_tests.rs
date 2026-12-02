//! Session snapshot tests: autosave caret updates, window close removal, and post-flush quit capture.
use super::Shell;
use super::registry::set_session_writer_for_test;
use super::tests::{app, cmd, notes, open, real};
use gpui::AppContext;
use runtime::test_support::IoPause;
use runtime::{AUTOSAVE_DELAY, CanonicalPath, SessionWriter, load_session};
use std::fs;

#[test]
fn autosave_updates_session_caret_for_crash_recovery() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let path = root.join("note.org");
    let session_file = root.join("session");
    fs::write(&path, "hello").unwrap();

    let mut app = app();
    let clock = app.executor();
    let (_, cx) = open(&mut app, path.clone());
    cx.update(|_, cx| {
        let writer = cx.new(|_| SessionWriter::new(session_file.clone()));
        set_session_writer_for_test(writer, cx);
    });

    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input(" world");
    clock.advance_clock(AUTOSAVE_DELAY);
    cx.run_until_parked();

    let entries = load_session(&session_file).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].path.as_path(), path.as_path());
    assert_eq!(entries[0].caret, "hello world".len());
}

#[test]
fn closing_window_removes_it_from_session_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let (a, b) = notes(&root, "#+title: A\n", "#+title: B\n");
    let ca = CanonicalPath::resolve(&a).unwrap();
    let cb = CanonicalPath::resolve(&b).unwrap();
    let session_file = root.join("session");

    let app = app();
    app.update(|cx| {
        crate::init(cx);
        let writer = cx.new(|_| SessionWriter::new(session_file.clone()));
        set_session_writer_for_test(writer, cx);
        crate::open_or_focus(ca.clone(), cx);
        crate::open_or_focus(cb.clone(), cx);
    });
    app.run_until_parked();

    let wa = app.update(|cx| {
        cx.windows()
            .into_iter()
            .filter_map(|w| w.downcast::<Shell>())
            .find(|w| w.read_with(cx, |s, _| s.path == ca).unwrap_or(false))
            .unwrap()
    });
    app.update(|cx| {
        let _ = wa.update(cx, |s, w, cx| {
            if s.request_close(w, cx) {
                w.remove_window();
            }
        });
    });
    app.run_until_parked();

    let entries = load_session(&session_file).unwrap();
    assert_eq!(entries.len(), 1, "closed window removed from session");
    assert_eq!(entries[0].path, cb);

    app.update(|cx| {
        for w in cx.windows() {
            let _ = w.update(cx, |_, window, _| window.remove_window());
        }
    });
    app.run_until_parked();
}

#[test]
fn quit_captures_final_session_after_flush() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let path = root.join("note.org");
    let session_file = root.join("session");
    fs::write(&path, "start").unwrap();

    let mut app = app();
    let (shell, cx) = open(&mut app, path.clone());
    cx.update(|_, cx| {
        let writer = cx.new(|_| SessionWriter::new(session_file.clone()));
        set_session_writer_for_test(writer, cx);
    });

    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("!");
    let pause = IoPause::before();
    shell.update(cx, |s, cx| s.request_quit(cx));
    cx.run_until_parked();
    assert!(pause.try_take_started(), "dirty note flush paused");

    // Move caret to 0 (no text edit) while flush is in flight; final session snapshot runs AFTER flush.
    let page = shell.read_with(cx, |s, _| s.page.clone());
    page.update(cx, |p, cx| p.set_caret(0, cx));

    pause.disarm();
    pause.release();
    cx.run_until_parked();

    assert_eq!(fs::read_to_string(&path).unwrap(), "start!");
    let entries = load_session(&session_file).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].caret, 0, "quit captured post-flush caret");
}
