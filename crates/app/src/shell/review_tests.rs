//! Focused regression tests for PR #1 review findings (data loss, ownership, reload, the recent notes).
use super::registry::set_recent_file_for_test;
use super::tests::{app, cmd, follow, notes, open, real};
use runtime::test_support::IoPause;
use runtime::{AUTOSAVE_DELAY, CanonicalPath, load_recent};
use std::fs;

#[test]
fn edits_typed_while_navigation_is_saving_are_not_lost() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = notes(&real(&dir), "Jump [[file:b.org][to b]]\n", "#+title: B\n");
    let mut app = app();
    let (shell, cx) = open(&mut app, a.clone());

    let pause = IoPause::before();
    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("1");
    follow(&shell, cx, "to b");
    cx.run_until_parked();
    assert!(pause.try_take_started(), "write #1 paused");

    // Type another character while write #1 is in flight!
    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("2");

    // Release write #1 -> live flush sees newer revision and queues write #2.
    pause.release();
    cx.run_until_parked();
    assert!(pause.try_take_started(), "write #2 for extra char paused");

    pause.disarm();
    pause.release();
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
    let (shell, cx) = open(&mut app, path.clone());

    // Pause AFTER disk commit, before result delivery, to test the real result-delivery boundary.
    let pause = IoPause::after_commit();
    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("A");
    let closed_now = shell.update_in(cx, |s, w, cx| s.request_close(w, cx));
    assert!(!closed_now);
    cx.run_until_parked();
    assert!(pause.try_take_started(), "write #1 paused after commit");
    assert_eq!(fs::read_to_string(&path).unwrap(), "startA");

    // Type another char between disk commit and UI-thread result delivery.
    cx.simulate_input("B");
    pause.release();
    cx.run_until_parked();
    assert!(
        pause.try_take_started(),
        "second write flushed the extra char"
    );
    assert_eq!(
        cx.windows().len(),
        1,
        "window stays open until newest edit is saved"
    );

    pause.disarm();
    pause.release();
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
        let wins = super::tests::note_windows(cx);
        assert_eq!(wins.len(), 2);
        let find = |p: &CanonicalPath| {
            wins.iter()
                .find(|w| w.read_with(cx, |s, _| &s.path == p).unwrap_or(false))
                .cloned()
                .unwrap()
        };
        (find(&ca), find(&cb))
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

    super::tests::close_windows(&app);
}

#[test]
fn clean_quit_awaits_the_recent_notes_write() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let path = root.join("note.org");
    let recent_file = root.join("recent");
    fs::write(&path, "clean note\n").unwrap();

    let mut app = app();
    let (shell, cx) = open(&mut app, path.clone());
    cx.update(|_, cx| set_recent_file_for_test(recent_file.clone(), cx));

    let pause = IoPause::before();
    shell.update(cx, |s, cx| s.request_quit(cx));
    cx.run_until_parked();
    assert!(
        pause.try_take_started(),
        "clean quit must write the recent notes before exiting"
    );
    assert!(!recent_file.exists(), "the write is still paused");

    pause.release();
    cx.run_until_parked();
    let list = load_recent(&recent_file).unwrap().0;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].path, path);
}

#[test]
fn a_note_listed_twice_and_opened_twice_at_once_opens_one_window() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let a = root.join("a.org");
    let recent_file = root.join("recent");
    fs::write(&a, "base\n").unwrap();
    fs::write(
        &recent_file,
        format!("0\t{}\n5\t{}\n", a.display(), a.display()),
    )
    .unwrap();
    assert_eq!(load_recent(&recent_file).unwrap().0.len(), 1);

    // Even concurrent duplicate open_or_focus_at calls must open only one window.
    let ca = CanonicalPath::resolve(&a).unwrap();
    let app = app();
    app.update(|cx| {
        crate::init(cx);
        crate::open_or_focus_at(ca.clone(), None, false, cx).detach();
        crate::open_or_focus_at(ca.clone(), Some(2), false, cx).detach();
    });
    app.run_until_parked();
    app.update(|cx| assert_eq!(cx.windows().len(), 1));
    app.update(|cx| {
        let win = super::tests::note_windows(cx)[0].clone();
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
    super::tests::close_windows(&app);
}

#[test]
fn two_windows_in_the_same_notebook_share_one_index_and_quit_flushes_both() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = notes(&real(&dir), "#+title: A\n", "#+title: B\n");
    let ca = CanonicalPath::resolve(&a).unwrap();
    let cb = CanonicalPath::resolve(&b).unwrap();
    let app = app();
    app.update(|cx| {
        crate::init(cx);
        super::registry::set_tabs(vec![super::tests::folder(real(&dir))], None, cx);
        crate::open_or_focus(ca.clone(), cx);
        crate::open_or_focus(cb.clone(), cx);
    });
    app.run_until_parked();
    let (w1, w2) = app.update(|cx| {
        let wins = super::tests::note_windows(cx);
        assert_eq!(wins.len(), 2);
        let find = |p: &CanonicalPath| {
            wins.iter()
                .find(|w| w.read_with(cx, |s, _| &s.path == p).unwrap_or(false))
                .cloned()
                .unwrap()
        };
        (find(&ca), find(&cb))
    });
    let (idx1, idx2) = app.update(|cx| {
        let i1 = w1.read_with(cx, |s, _| s.notebook.entity_id()).unwrap();
        let i2 = w2.read_with(cx, |s, _| s.notebook.entity_id()).unwrap();
        (i1, i2)
    });
    assert_eq!(idx1, idx2, "shared NotebookIndex per notebook root");
    app.update(|cx| {
        let _ = w1.update(cx, |s, _, cx| {
            s.page.update(cx, |p, cx| {
                p.editor.type_text("A1");
                cx.emit(note_page::PageEvent::Changed(p.editor.note.revision()));
            });
        });
        let _ = w2.update(cx, |s, _, cx| {
            s.page.update(cx, |p, cx| {
                p.editor.type_text("B1");
                cx.emit(note_page::PageEvent::Changed(p.editor.note.revision()));
            });
        });
        let _ = w1.update(cx, |s, _, cx| s.request_quit(cx));
    });
    app.run_until_parked();
    assert!(fs::read_to_string(&a).unwrap().contains("A1"));
    assert!(fs::read_to_string(&b).unwrap().contains("B1"));
    super::tests::close_windows(&app);
}
