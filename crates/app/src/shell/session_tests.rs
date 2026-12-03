//! Session snapshot tests, and leaving: overlays, conflict dialogs, and quit signals.
use super::Shell;
use super::registry::{
    quit_count_for_test, quit_on_signal, set_session_writer_for_test, watch_exit_status,
};
use super::tests::{app, cmd, notes, open, real};
use runtime::test_support::IoPause;
use runtime::{AUTOSAVE_DELAY, CanonicalPath, QuitSignal, load_session};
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
    cx.update(|_, cx| set_session_writer_for_test(session_file.clone(), cx));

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
        set_session_writer_for_test(session_file.clone(), cx);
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
    cx.update(|_, cx| set_session_writer_for_test(session_file.clone(), cx));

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

#[test]
fn parses_file_urls_and_raw_paths_and_ignores_other_schemes() {
    use std::path::PathBuf;
    assert_eq!(
        crate::parse_open_url("file:///Users/a/my%20note.org"),
        Some(PathBuf::from("/Users/a/my note.org"))
    );
    assert_eq!(
        crate::parse_open_url("file://localhost/tmp/a.org?x=1#top"),
        Some(PathBuf::from("/tmp/a.org"))
    );
    assert_eq!(
        crate::parse_open_url("/tmp/direct.org"),
        Some(PathBuf::from("/tmp/direct.org"))
    );
    assert_eq!(crate::parse_open_url("https://example.com/a.org"), None);
    assert_eq!(crate::parse_open_url(""), None);
}

#[test]
fn close_with_open_picker_dismisses_it_saves_and_closes() {
    let dir = tempfile::tempdir().unwrap();
    let path = real(&dir).join("note.org");
    fs::write(&path, "start").unwrap();
    let mut app = app();
    let (shell, cx) = open(&mut app, path.clone());
    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("!");
    cx.simulate_keystrokes(super::guard_tests::date_key());
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, cx| s.page.read(cx).has_overlay()));

    shell.update_in(cx, |s, w, cx| s.request_close(w, cx));
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(&path).unwrap(), "start!");
    assert_eq!(
        cx.windows().len(),
        0,
        "the picker does not keep the window open"
    );
}

#[test]
fn quit_with_open_picker_dismisses_it_saves_and_quits() {
    let dir = tempfile::tempdir().unwrap();
    let path = real(&dir).join("note.org");
    fs::write(&path, "start").unwrap();
    let mut app = app();
    let (shell, cx) = open(&mut app, path.clone());
    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("!");
    cx.simulate_keystrokes(super::guard_tests::date_key());
    cx.run_until_parked();

    shell.update(cx, |s, cx| s.request_quit(cx));
    cx.run_until_parked();
    assert!(!shell.read_with(cx, |s, cx| s.page.read(cx).has_overlay()));
    assert_eq!(fs::read_to_string(&path).unwrap(), "start!");
    assert_eq!(cx.update(|_, cx| quit_count_for_test(cx)), 1);
}

/// Edit the note, then change it on disk, so the next save hits a conflict.
fn conflicted<'a>(
    app: &'a mut gpui::TestAppContext,
    path: &std::path::Path,
) -> (gpui::Entity<Shell>, &'a mut gpui::VisualTestContext) {
    let (shell, cx) = open(app, path.to_path_buf());
    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input(" mine");
    fs::write(path, "theirs").unwrap();
    (shell, cx)
}

#[test]
fn conflict_on_close_asks_and_keep_mine_overwrites_disk() {
    let dir = tempfile::tempdir().unwrap();
    let path = real(&dir).join("note.org");
    fs::write(&path, "start").unwrap();
    let mut app = app();
    let (shell, cx) = conflicted(&mut app, &path);

    assert!(!shell.update_in(cx, |s, w, cx| s.request_close(w, cx)));
    cx.run_until_parked();
    assert!(
        cx.has_pending_prompt(),
        "a conflict asks instead of refusing"
    );
    assert_eq!(cx.windows().len(), 1);

    cx.simulate_prompt_answer("Keep mine");
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(&path).unwrap(), "start mine");
    assert_eq!(cx.windows().len(), 0);
}

#[test]
fn conflict_on_quit_asks_and_cancel_stays_then_discard_quits_leaving_disk() {
    let dir = tempfile::tempdir().unwrap();
    let path = real(&dir).join("note.org");
    fs::write(&path, "start").unwrap();
    let mut app = app();
    let (shell, cx) = conflicted(&mut app, &path);

    shell.update(cx, |s, cx| s.request_quit(cx));
    cx.run_until_parked();
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| quit_count_for_test(cx)), 0);
    assert_eq!(super::tests::text(&shell, cx), "start mine");

    shell.update(cx, |s, cx| s.request_quit(cx));
    cx.run_until_parked();
    assert!(cx.has_pending_prompt(), "after Cancel, Quit asks again");
    cx.simulate_prompt_answer("Discard mine");
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| quit_count_for_test(cx)), 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), "theirs");
}

#[cfg(unix)]
#[test]
fn failed_write_on_quit_asks_and_try_again_saves() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let path = root.join("note.org");
    fs::write(&path, "start").unwrap();
    let mut app = app();
    let (shell, cx) = open(&mut app, path.clone());
    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("!");
    let mode = |m| fs::set_permissions(&root, fs::Permissions::from_mode(m)).unwrap();

    mode(0o555);
    shell.update(cx, |s, cx| s.request_quit(cx));
    cx.run_until_parked();
    assert!(cx.has_pending_prompt(), "a failed write asks");
    assert_eq!(cx.update(|_, cx| quit_count_for_test(cx)), 0);

    mode(0o755);
    cx.simulate_prompt_answer("Try again");
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(&path).unwrap(), "start!");
    assert_eq!(cx.update(|_, cx| quit_count_for_test(cx)), 1);
}

#[test]
fn second_ctrl_c_quits_without_waiting_for_the_answer() {
    let dir = tempfile::tempdir().unwrap();
    let path = real(&dir).join("note.org");
    fs::write(&path, "start").unwrap();
    let mut app = app();
    let (_, cx) = conflicted(&mut app, &path);

    cx.update(|_, cx| quit_on_signal(QuitSignal::Interrupt, cx));
    cx.run_until_parked();
    assert!(cx.has_pending_prompt());
    assert_eq!(cx.update(|_, cx| quit_count_for_test(cx)), 0);

    cx.update(|_, cx| quit_on_signal(QuitSignal::Interrupt, cx));
    assert_eq!(cx.update(|_, cx| quit_count_for_test(cx)), 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), "theirs");
}

#[test]
fn sigterm_saves_what_it_can_and_quits_without_asking() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let (a, b) = super::tests::notes(&root, "a", "b");
    let mut app = app();
    let (_, cx_b) = open(&mut app, b.clone());
    cx_b.simulate_keystrokes(&cmd("end"));
    cx_b.simulate_input("!");
    let (_, cx) = conflicted(&mut app, &a);

    cx.update(|_, cx| quit_on_signal(QuitSignal::Terminate, cx));
    cx.run_until_parked();
    assert!(!cx.has_pending_prompt());
    assert_eq!(cx.update(|_, cx| quit_count_for_test(cx)), 1);
    assert_eq!(fs::read_to_string(&a).unwrap(), "theirs");
    assert_eq!(fs::read_to_string(&b).unwrap(), "b!");
}

#[test]
fn signal_quits_exit_with_128_plus_the_signal() {
    for (signal, status) in [(QuitSignal::Interrupt, 130), (QuitSignal::Terminate, 143)] {
        let dir = tempfile::tempdir().unwrap();
        let path = real(&dir).join("note.org");
        fs::write(&path, "start").unwrap();
        let mut app = app();
        let (_, cx) = open(&mut app, path);
        let cell = std::rc::Rc::new(std::cell::Cell::new(0));
        cx.update(|_, cx| watch_exit_status(cell.clone(), cx));
        cx.update(|_, cx| quit_on_signal(signal, cx));
        cx.run_until_parked();
        assert_eq!(cell.get(), status, "{signal:?}");
    }
}

/// Quit the way the OS menu or a logout does, running only the app's quit hooks.
fn platform_quit(cx: &gpui::TestAppContext) {
    cx.update(|cx| cx.shutdown());
}

#[test]
fn a_quit_the_app_did_not_start_still_saves_open_notes() {
    let dir = tempfile::tempdir().unwrap();
    let path = real(&dir).join("note.org");
    fs::write(&path, "start").unwrap();
    let mut app = app();
    let (_, cx) = open(&mut app, path.clone());
    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("!");

    platform_quit(cx);
    assert_eq!(fs::read_to_string(&path).unwrap(), "start!");
}

#[test]
fn a_quit_the_app_did_not_start_leaves_a_file_changed_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let path = real(&dir).join("note.org");
    fs::write(&path, "start").unwrap();
    let mut app = app();
    let (_, cx) = conflicted(&mut app, &path);

    platform_quit(cx);
    assert_eq!(fs::read_to_string(&path).unwrap(), "theirs");
}
