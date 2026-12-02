//! Focused regression tests for PR #1 review findings (data loss, ownership, reload, session).
use super::Shell;
use super::registry::{set_session_writer_for_test, set_store_for_test};
use super::tests::{app, cmd, follow, notes, open, real, text};
use gpui::AppContext;
use runtime::{
    AUTOSAVE_DELAY, CanonicalPath, DocumentStore, IoPool, SessionWriter, WatchEvent, WriterGate,
    load_session,
};
use std::fs;

#[test]
fn edits_typed_while_navigation_is_saving_are_not_lost() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = notes(&real(&dir), "Jump [[file:b.org][to b]]\n", "#+title: B\n");
    let mut app = app();
    let (gate, ctrl) = WriterGate::pair();
    app.update(|cx| {
        let store = cx.new(|_| DocumentStore::new(IoPool::Background).with_gate(gate));
        set_store_for_test(store, cx);
    });
    let (shell, cx) = open(&mut app, a.clone());

    // Edit note A and trigger navigation while writer is paused.
    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("1");
    follow(&shell, cx, "to b");
    cx.run_until_parked();
    assert!(ctrl.try_take_started(), "write #1 paused at gate");

    // Type another character while write #1 is in flight!
    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("2");

    // Release write #1 -> live flush sees newer revision and queues write #2.
    ctrl.release();
    cx.run_until_parked();
    assert!(
        ctrl.try_take_started(),
        "write #2 for extra char paused at gate"
    );

    ctrl.release();
    cx.run_until_parked();
    assert_eq!(
        fs::read_to_string(&a).unwrap(),
        "Jump [[file:b.org][to b]]\n12"
    );
    assert_eq!(
        shell.read_with(cx, |s, _| s.path.as_path().to_path_buf()),
        b
    );
}

#[test]
fn edits_typed_while_close_is_saving_reach_disk_before_closing() {
    let dir = tempfile::tempdir().unwrap();
    let path = real(&dir).join("note.org");
    fs::write(&path, "start").unwrap();
    let mut app = app();
    let (gate, ctrl) = WriterGate::pair();
    app.update(|cx| {
        let store = cx.new(|_| DocumentStore::new(IoPool::Background).with_gate(gate));
        set_store_for_test(store, cx);
    });
    let (shell, cx) = open(&mut app, path.clone());

    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("A");
    let closed_now = shell.update_in(cx, |s, w, cx| s.request_close(w, cx));
    assert!(!closed_now);
    cx.run_until_parked();
    assert!(ctrl.try_take_started());

    // Type another char while close flush is paused.
    cx.simulate_input("B");
    ctrl.release();
    cx.run_until_parked();
    assert!(
        ctrl.try_take_started(),
        "second write flushed the extra char"
    );
    assert_eq!(
        cx.windows().len(),
        1,
        "window stays open until newest edit is saved"
    );

    ctrl.release();
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(&path).unwrap(), "startAB");
    assert_eq!(cx.windows().len(), 0);
}

#[test]
fn following_link_to_already_open_dirty_note_preserves_dirty_state() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = notes(
        &real(&dir),
        "Link [[id:target-b][to b]]\n",
        ":PROPERTIES:\n:ID: target-b\n:END:\n#+title: B\nbody",
    );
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
        assert_eq!(wins.len(), 2);
        (wins[0], wins[1])
    });

    // Edit note B in window 2 (leaving it dirty with autosave pending).
    app.update(|cx| {
        let _ = wb.update(cx, |s, _, cx| {
            s.page.update(cx, |p, cx| {
                p.editor.type_text("EDITED ");
                cx.emit(note_page::PageEvent::Changed(p.editor.note.revision()));
            });
        });
    });

    // Follow link from window 1 to [[id:target-b]].
    app.update(|cx| {
        let _ = wa.update(cx, |s, w, cx| s.follow("id:target-b", w, cx));
    });
    app.run_until_parked();

    // Window 2 must still be dirty (NOT reset to clean), and window 1 stayed on note A.
    app.update(|cx| {
        let clean_b = super::store(cx).read(cx).is_clean(&cb, cx);
        assert!(
            !clean_b,
            "following link must not wipe open note's dirty state"
        );
        let path_a = wa.read_with(cx, |s, _| s.path.clone()).unwrap();
        assert_eq!(path_a, ca);
    });

    // Autosave for window 2 still fires and persists the edit to disk.
    app.executor().advance_clock(AUTOSAVE_DELAY);
    app.run_until_parked();
    assert!(fs::read_to_string(&b).unwrap().contains("EDITED "));

    app.update(|cx| {
        for w in cx.windows() {
            let _ = w.update(cx, |_, window, _| window.remove_window());
        }
    });
    app.run_until_parked();
}

#[test]
fn deferred_reload_does_not_apply_stale_text_after_disk_reverts() {
    let dir = tempfile::tempdir().unwrap();
    let path = real(&dir).join("note.org");
    fs::write(&path, "v1\n").unwrap();
    let mut app = app();
    let (shell, cx) = open(&mut app, path.clone());

    shell.update(cx, |s, cx| {
        let path = s.path.clone();
        s.store.update(cx, |st, cx| {
            st.send(&path, runtime::Input::LeaseChanged { leased: true }, cx)
        });
    });

    // External tool writes v2 while leased -> reload deferred.
    fs::write(&path, "v2\n").unwrap();
    shell.update(cx, |s, cx| {
        let ev = WatchEvent::Changed(vec![path.clone()]);
        s.notebook
            .update(cx, |nb, cx| nb.dispatch_watch_event(&ev, cx));
    });
    cx.run_until_parked();
    assert_eq!(text(&shell, cx), "v1\n");

    // Disk reverts back to v1 before lease clears.
    fs::write(&path, "v1\n").unwrap();
    shell.update(cx, |s, cx| {
        let ev = WatchEvent::Changed(vec![path.clone()]);
        s.notebook
            .update(cx, |nb, cx| nb.dispatch_watch_event(&ev, cx));
    });
    cx.run_until_parked();

    // Clearing the lease must NOT restore stale v2!
    shell.update(cx, |s, cx| {
        let path = s.path.clone();
        s.store.update(cx, |st, cx| {
            st.send(&path, runtime::Input::LeaseChanged { leased: false }, cx)
        });
    });
    cx.run_until_parked();
    assert_eq!(text(&shell, cx), "v1\n");
}

#[test]
fn clean_quit_awaits_final_session_write() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let path = root.join("note.org");
    let session_file = root.join("session");
    fs::write(&path, "clean note\n").unwrap();

    let mut app = app();
    let (gate, ctrl) = WriterGate::pair();
    app.update(|cx| {
        let writer = cx
            .new(|_| SessionWriter::new(session_file.clone(), IoPool::Background).with_gate(gate));
        set_session_writer_for_test(writer, cx);
    });
    let (shell, cx) = open(&mut app, path.clone());

    shell.update(cx, |s, cx| s.request_quit(cx));
    cx.run_until_parked();
    assert!(
        ctrl.try_take_started(),
        "clean quit must flush session before exiting"
    );
    assert!(!session_file.exists(), "session write still paused at gate");

    ctrl.release();
    cx.run_until_parked();
    let entries = load_session(&session_file).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].path.as_path(), path.as_path());
}

#[test]
fn session_resume_deduplicates_and_never_opens_unowned_duplicate_window() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let a = root.join("a.org");
    let session_file = root.join("session");
    fs::write(&a, "base\n").unwrap();
    fs::write(
        &session_file,
        format!("0\t{}\n5\t{}\n", a.display(), a.display()),
    )
    .unwrap();
    assert_eq!(load_session(&session_file).unwrap().len(), 1);

    // Even direct duplicate open_window calls must focus the existing window instead of opening a second.
    let app = app();
    app.update(|cx| {
        crate::init(cx);
        crate::open_window(a.clone(), None, cx).unwrap();
        crate::open_window(a.clone(), Some(2), cx).unwrap();
        assert_eq!(cx.windows().len(), 1);
    });
    app.run_until_parked();
    app.update(|cx| {
        let win = cx.windows()[0].downcast::<Shell>().unwrap();
        let _ = win.update(cx, |s, _, cx| {
            s.page.update(cx, |p, cx| {
                p.editor.type_text("saved ");
                cx.emit(note_page::PageEvent::Changed(p.editor.note.revision()));
            });
            s.save_now(cx);
        });
    });
    app.run_until_parked();
    assert_eq!(fs::read_to_string(&a).unwrap(), "saved base\n");
    app.update(|cx| {
        for w in cx.windows() {
            let _ = w.update(cx, |_, window, _| window.remove_window());
        }
    });
    app.run_until_parked();
}

#[test]
fn reload_is_blocked_while_keep_mine_write_is_in_flight() {
    let dir = tempfile::tempdir().unwrap();
    let path = real(&dir).join("note.org");
    fs::write(&path, "base").unwrap();
    let mut app = app();
    let (gate, ctrl) = WriterGate::pair();
    app.update(|cx| {
        let store = cx.new(|_| DocumentStore::new(IoPool::Background).with_gate(gate));
        set_store_for_test(store, cx);
    });
    let (shell, cx) = open(&mut app, path.clone());

    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("-local");
    fs::write(&path, "external").unwrap();
    shell.update(cx, |s, cx| {
        let ev = WatchEvent::Changed(vec![path.clone()]);
        s.notebook
            .update(cx, |nb, cx| nb.dispatch_watch_event(&ev, cx));
    });
    cx.run_until_parked();
    shell.read_with(cx, |s, cx| assert!(s.is_conflict(cx)));

    // Pause Keep mine at gate, then attempt Reload while the write is still in flight.
    shell.update(cx, |s, cx| s.keep_mine(cx));
    cx.run_until_parked();
    assert!(ctrl.try_take_started(), "Keep mine write paused at gate");

    shell.update(cx, |s, cx| s.reload_from_disk(cx));
    cx.run_until_parked();

    ctrl.release();
    cx.run_until_parked();
    assert_eq!(text(&shell, cx), "base-local");
    assert_eq!(fs::read_to_string(&path).unwrap(), "base-local");
    shell.read_with(cx, |s, cx| {
        assert!(!s.is_conflict(cx));
        assert_eq!(s.error, None);
    });
}

#[test]
fn deleted_open_note_enters_conflict_and_keep_mine_recreates_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = real(&dir).join("note.org");
    fs::write(&path, "base\n").unwrap();
    let mut app = app();
    let (shell, cx) = open(&mut app, path.clone());

    fs::remove_file(&path).unwrap();
    shell.update(cx, |s, cx| {
        let ev = WatchEvent::Changed(vec![path.clone()]);
        s.notebook
            .update(cx, |nb, cx| nb.dispatch_watch_event(&ev, cx));
    });
    cx.run_until_parked();
    shell.read_with(cx, |s, cx| {
        assert!(s.is_conflict(cx), "deleted open note must surface conflict");
    });

    shell.update(cx, |s, cx| s.keep_mine(cx));
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(&path).unwrap(), "base\n");
    shell.read_with(cx, |s, cx| {
        assert!(!s.is_conflict(cx));
        assert_eq!(s.error, None);
    });
}

#[test]
fn reverting_disk_to_base_clears_conflict_and_resumes_autosave() {
    let dir = tempfile::tempdir().unwrap();
    let path = real(&dir).join("note.org");
    fs::write(&path, "base\n").unwrap();
    let mut app = app();
    let clock = app.executor();
    let (shell, cx) = open(&mut app, path.clone());

    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("mine");
    fs::write(&path, "external\n").unwrap();
    shell.update(cx, |s, cx| {
        let ev = WatchEvent::Changed(vec![path.clone()]);
        s.notebook
            .update(cx, |nb, cx| nb.dispatch_watch_event(&ev, cx));
    });
    cx.run_until_parked();
    shell.read_with(cx, |s, cx| assert!(s.is_conflict(cx)));

    fs::write(&path, "base\n").unwrap();
    shell.update(cx, |s, cx| {
        let ev = WatchEvent::Changed(vec![path.clone()]);
        s.notebook
            .update(cx, |nb, cx| nb.dispatch_watch_event(&ev, cx));
    });
    cx.run_until_parked();
    shell.read_with(cx, |s, cx| {
        assert!(
            !s.is_conflict(cx),
            "reverting disk to base must clear conflict"
        );
    });
    clock.advance_clock(AUTOSAVE_DELAY);
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(&path).unwrap(), "base\nmine");
}
