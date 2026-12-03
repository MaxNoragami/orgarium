//! Session snapshot tests: autosave caret updates, window close removal, and post-flush quit capture.
use super::Shell;
use super::registry::{quit_count_for_test, set_session_writer_for_test};
use super::tests::{app, cmd, notes, open, real};
use runtime::test_support::IoPause;
use runtime::{AUTOSAVE_DELAY, CanonicalPath, load_session};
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
fn quit_timeout_surfaces_failing_note_and_reason_in_header() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let path = root.join("blocked.org");
    fs::write(&path, "start").unwrap();

    let mut app = app();
    let clock = app.executor();
    let (shell, cx) = open(&mut app, path.clone());

    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("!");
    let pause = IoPause::before();
    shell.update(cx, |s, cx| s.request_quit(cx));
    cx.run_until_parked();
    assert!(pause.try_take_started());

    clock.advance_clock(std::time::Duration::from_secs(3));
    cx.run_until_parked();

    let err = shell.read_with(cx, |s, _| s.error.clone());
    assert!(
        err.as_deref()
            .is_some_and(|e| e.contains("blocked") && e.contains("timed out")),
        "expected visible timeout error naming note, got: {err:?}"
    );
    pause.release();
    cx.run_until_parked();
}

#[test]
fn close_and_multi_window_quit_surface_conflict_with_note_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let (a, b) = notes(&root, "#+title: A\n", "#+title: B\n");
    let ca = CanonicalPath::resolve(&a).unwrap();
    let cb = CanonicalPath::resolve(&b).unwrap();

    let app = app();
    app.update(|cx| {
        crate::init(cx);
        crate::open_or_focus(ca.clone(), cx);
        crate::open_or_focus(cb.clone(), cx);
    });
    app.run_until_parked();

    let (wa, wb) = app.update(|cx| {
        let wins: Vec<_> = cx
            .windows()
            .into_iter()
            .filter_map(|w| w.downcast::<Shell>())
            .collect();
        let find = |p: &CanonicalPath| {
            wins.iter()
                .copied()
                .find(|w| w.read_with(cx, |s, _| &s.path == p).unwrap_or(false))
                .unwrap()
        };
        (find(&ca), find(&cb))
    });

    // Edit B and modify B externally so save hits Conflict.
    app.update(|cx| {
        let _ = wb.update(cx, |s, _, cx| {
            s.page.update(cx, |p, cx| {
                p.editor.type_text("local ");
                cx.emit(note_page::PageEvent::Changed(p.editor.note.revision()));
            });
        });
    });
    fs::write(&b, "external change\n").unwrap();

    // Closing B fails with a visible error naming note B.
    app.update(|cx| {
        let _ = wb.update(cx, |s, w, cx| assert!(!s.request_close(w, cx)));
    });
    app.run_until_parked();
    let err_b = app.update(|cx| wb.read_with(cx, |s, _| s.error.clone()).unwrap());
    assert!(
        err_b
            .as_deref()
            .is_some_and(|e| e.contains("b") && e.contains("changed on disk")),
        "close failure must name note and reason, got: {err_b:?}"
    );

    // Quitting from window A surfaces B's conflict on window B instead of silently failing.
    app.update(|cx| {
        let _ = wb.update(cx, |s, _, _| s.error = None);
        let _ = wa.update(cx, |s, _, cx| s.request_quit(cx));
    });
    app.run_until_parked();
    let err_b2 = app.update(|cx| wb.read_with(cx, |s, _| s.error.clone()).unwrap());
    assert!(
        err_b2
            .as_deref()
            .is_some_and(|e| e.contains("b") && e.contains("changed on disk")),
        "multi-window quit must surface blocking note and reason, got: {err_b2:?}"
    );

    app.update(|cx| {
        for w in cx.windows() {
            let _ = w.update(cx, |_, window, _| window.remove_window());
        }
    });
    app.run_until_parked();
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
fn stalled_session_write_does_not_block_quit_past_deadline() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let path = root.join("note.org");
    let session_file = root.join("session");
    fs::write(&path, "clean note\n").unwrap();

    let mut app = app();
    let clock = app.executor();
    let (shell, cx) = open(&mut app, path.clone());
    cx.update(|_, cx| set_session_writer_for_test(session_file.clone(), cx));

    let pause = IoPause::before();
    shell.update(cx, |s, cx| s.request_quit(cx));
    cx.run_until_parked();
    assert!(pause.try_take_started(), "final session write paused");
    assert_eq!(
        cx.update(|_, cx| quit_count_for_test(cx)),
        0,
        "quit waits for session write before deadline"
    );

    clock.advance_clock(std::time::Duration::from_secs(3));
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| quit_count_for_test(cx)),
        1,
        "stalled session write must not block quit past deadline"
    );

    pause.release();
    cx.run_until_parked();
}

#[test]
fn edit_between_flush_and_close_keeps_window_open_and_edit_intact() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let path = root.join("note.org");
    fs::write(&path, "start").unwrap();

    let mut app = app();
    let (shell, cx) = open(&mut app, path.clone());
    let store = shell.read_with(cx, |s, _| s.store.clone());

    let pause = IoPause::before();
    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("A");
    assert!(!shell.update_in(cx, |s, w, cx| s.request_close(w, cx)));
    cx.run_until_parked();
    assert!(pause.try_take_started(), "flush write paused");

    // Inject an edit after flush_for_leave resolves Ok but before request_close's update_in runs.
    let shell_edit = shell.clone();
    let target = CanonicalPath::resolve(&path).unwrap();
    let injected = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let injected_flag = std::sync::Arc::clone(&injected);
    let _sub = cx.update(|_, cx| {
        cx.subscribe(&store, move |_, ev: &runtime::StoreEvent, cx| {
            if let runtime::StoreEvent::Saved { path, .. } = ev
                && *path == target
                && !injected_flag.swap(true, std::sync::atomic::Ordering::AcqRel)
            {
                let shell = shell_edit.clone();
                cx.spawn(async move |cx| {
                    // Spawn a second turn so flush_for_leave runs its can_leave_with check first,
                    // placing this edit right before request_close's update_in closes the window.
                    cx.spawn(async move |cx| {
                        cx.update(|cx| {
                            shell.update(cx, |s, cx| {
                                s.page.update(cx, |p, cx| {
                                    p.editor.type_text("B");
                                    cx.emit(note_page::PageEvent::Changed(
                                        p.editor.note.revision(),
                                    ));
                                });
                            });
                        });
                    })
                    .detach();
                })
                .detach();
            }
        })
    });

    pause.disarm();
    pause.release();
    cx.run_until_parked();

    assert!(injected.load(std::sync::atomic::Ordering::Acquire));
    assert_eq!(
        cx.windows().len(),
        1,
        "window must stay open when edited between flush and close"
    );
    assert_eq!(
        super::tests::text(&shell, cx),
        "startAB",
        "edit made between flush and close must be kept"
    );
    let err = shell.read_with(cx, |s, _| s.error.clone());
    assert!(
        err.as_deref()
            .is_some_and(|e| e.contains("changed while closing; try again")),
        "expected close-race message, got: {err:?}"
    );
}

#[test]
fn edit_during_final_session_write_cancels_quit_and_keeps_edit() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let path = root.join("note.org");
    let session_file = root.join("session");
    fs::write(&path, "start").unwrap();

    let mut app = app();
    let (shell, cx) = open(&mut app, path.clone());
    cx.update(|_, cx| set_session_writer_for_test(session_file.clone(), cx));

    let pause = IoPause::before();
    shell.update(cx, |s, cx| s.request_quit(cx));
    cx.run_until_parked();
    assert!(pause.try_take_started(), "final session write paused");
    assert_eq!(cx.update(|_, cx| quit_count_for_test(cx)), 0);

    // Edit the note while flush_final_session is still in flight.
    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("!");

    pause.disarm();
    pause.release();
    cx.run_until_parked();

    assert_eq!(
        cx.update(|_, cx| quit_count_for_test(cx)),
        0,
        "quit must be aborted when edited during final session write"
    );
    assert_eq!(super::tests::text(&shell, cx), "start!");
    let err = shell.read_with(cx, |s, _| s.error.clone());
    assert_eq!(
        err.as_deref(),
        Some("note: changed while quitting; try again")
    );
}
