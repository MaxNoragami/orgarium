use super::{Shell, Step};
use gpui::{Entity, TestAppContext, TestDispatcher, VisualTestContext, px, size};
use std::{fs, path::Path, path::PathBuf, time::Duration};

/// `key` with the platform's command modifier, as the app binds it: Cmd on macOS, Ctrl elsewhere.
pub(super) fn cmd(key: &str) -> String {
    let m = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    format!("{m}-{key}")
}

/// The platform's Back or Forward key, as the app binds it.
pub(super) fn step_key(step: Step) -> &'static str {
    let [back, forward] = super::header::step_keys(cfg!(target_os = "macos"));
    match step {
        Step::Back => back,
        Step::Forward => forward,
    }
}

/// The temporary folder `dir`, with symbolic links resolved, as the app names the notes in it.
pub(super) fn real(dir: &tempfile::TempDir) -> PathBuf {
    dir.path().canonicalize().unwrap()
}

pub(super) fn app() -> TestAppContext {
    let text = gpui_platform::current_platform(true).text_system();
    let app = TestAppContext::build_with_text_system(TestDispatcher::new(7), None, text);
    app.update(|cx| super::init_store(cx, runtime::IoPool::Background));
    app
}

pub(super) fn open(
    app: &mut TestAppContext,
    path: PathBuf,
) -> (Entity<Shell>, &mut VisualTestContext) {
    app.update(crate::init);
    let (shell, cx) = app.add_window_view(move |window, cx| Shell::open(path, window, cx).unwrap());
    cx.simulate_resize(size(px(900.), px(800.)));
    cx.run_until_parked();
    (shell, cx)
}

pub(super) fn text(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> String {
    shell.read_with(cx, |s, cx| s.page.read(cx).text().to_owned())
}

pub(super) fn caret(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> usize {
    shell.read_with(cx, |s, cx| s.page.read(cx).editor.sel.head)
}

/// Put the caret inside the first `label` of the open note and follow the link there.
pub(super) fn follow(shell: &Entity<Shell>, cx: &mut VisualTestContext, label: &str) -> usize {
    let at = text(shell, cx).find(label).unwrap() + 1;
    let page = shell.read_with(cx, |s, _| s.page.clone());
    page.update(cx, |p, cx| p.set_caret(at, cx));
    cx.simulate_keystrokes(&cmd("enter"));
    at
}

pub(super) fn notes(dir: &Path, a: &str, b: &str) -> (PathBuf, PathBuf) {
    let (pa, pb) = (dir.join("a.org"), dir.join("b.org"));
    fs::write(&pa, a).unwrap();
    fs::write(&pb, b).unwrap();
    (pa, pb)
}

#[test]
fn saves_exact_source_and_autosaves_edits() {
    let dir = tempfile::tempdir().unwrap();
    let path = real(&dir).join("note.org");
    let source = "\n#+TiTlE: Sample  \n\nText with *bold* and λ";
    fs::write(&path, source).unwrap();
    let mut app = app();
    let clock = app.executor();
    let (_, cx) = open(&mut app, path.clone());
    cx.simulate_keystrokes(&cmd("s"));
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("!");
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    clock.advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(&path).unwrap(), format!("{source}!"));
    cx.simulate_input("?");
    cx.simulate_keystrokes(&cmd("s"));
    assert_eq!(fs::read_to_string(&path).unwrap(), format!("{source}!?"));
}

#[test]
fn follows_a_saved_heading_id_and_restores_the_caret_on_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = real(&dir).join("note.org");
    let source = "Jump to [[id:new][there]].\n\n* Target\n:PROPERTIES:\n:ID: old\n:END:\n";
    fs::write(&path, source).unwrap();
    let mut app = app();
    let (shell, cx) = open(&mut app, path.clone());
    let page = shell.read_with(cx, |s, _| s.page.clone());
    page.update(cx, |p, cx| p.set_caret(source.find("old").unwrap(), cx));
    cx.simulate_keystrokes("shift-right shift-right shift-right");
    cx.simulate_input("new");
    let link_caret = follow(&shell, cx, "there");
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        source.replace("old", "new")
    );
    assert_eq!(caret(&shell, cx), source.find("* Target").unwrap());
    cx.simulate_keystrokes(step_key(Step::Back));
    assert_eq!(caret(&shell, cx), link_caret);
}

#[test]
fn an_id_opens_where_its_heading_is_now() {
    let dir = tempfile::tempdir().unwrap();
    let target = "* Other\n* Target\n:PROPERTIES:\n:ID: t\n:END:\n";
    let (a, b) = notes(&real(&dir), "See [[id:t][target]].\n", target);
    let mut app = app();
    let (shell, cx) = open(&mut app, a);
    let moved = format!("* New first\nText\n{target}");
    fs::write(&b, &moved).unwrap();
    follow(&shell, cx, "target");
    assert_eq!(text(&shell, cx), moved);
    assert_eq!(caret(&shell, cx), moved.find("* Target").unwrap());
}

/// Follow the link to a target that `gone` takes away after the index is read: the page and history stay, and the failure shows.
fn stays_when_the_target_is_gone(gone: impl FnOnce(&Path)) {
    let dir = tempfile::tempdir().unwrap();
    let a_text = "See [[id:t][target]].\n";
    let (a, b) = notes(
        &real(&dir),
        a_text,
        "* Target\n:PROPERTIES:\n:ID: t\n:END:\n",
    );
    let mut app = app();
    let (shell, cx) = open(&mut app, a.clone());
    gone(&b);
    let at = follow(&shell, cx, "target");
    shell.read_with(cx, |s, _| {
        assert_eq!(s.path.as_path(), a);
        assert!(!s.history.can(Step::Back) && !s.history.can(Step::Forward));
        assert!(s.error.is_some(), "the failure shows");
    });
    assert_eq!(text(&shell, cx), a_text);
    assert_eq!(caret(&shell, cx), at);
}

#[test]
fn a_target_whose_id_went_leaves_the_page_and_the_history() {
    stays_when_the_target_is_gone(|b| fs::write(b, "* Target, its ID gone\n").unwrap());
}

#[test]
fn a_deleted_target_leaves_the_page_and_the_history() {
    stays_when_the_target_is_gone(|b| fs::remove_file(b).unwrap());
}

#[test]
fn back_reads_the_note_again_and_its_new_ids_lead_somewhere() {
    let dir = tempfile::tempdir().unwrap();
    let (a, _) = notes(
        &real(&dir),
        "See [[id:t][target]].\n",
        "* Target\n:PROPERTIES:\n:ID: t\n:END:\n",
    );
    let mut app = app();
    let (shell, cx) = open(&mut app, a.clone());
    follow(&shell, cx, "target");
    let grown = "See [[id:new][the new part]].\n* New\n:PROPERTIES:\n:ID: new\n:END:\n";
    fs::write(&a, grown).unwrap();
    cx.simulate_keystrokes(step_key(Step::Back));
    assert_eq!(text(&shell, cx), grown);
    follow(&shell, cx, "the new part");
    shell.read_with(cx, |s, _| {
        assert_eq!(s.path.as_path(), a);
        assert_eq!(s.error, None);
    });
    assert_eq!(caret(&shell, cx), grown.find("* New").unwrap());
}

#[test]
fn edits_in_two_notes_save_across_a_link_and_back() {
    let dir = tempfile::tempdir().unwrap();
    let (a_text, b_text) = (
        "See [[id:t][target]].\n",
        "* Target\n:PROPERTIES:\n:ID: t\n:END:\n",
    );
    let (a, b) = notes(&real(&dir), a_text, b_text);
    let mut app = app();
    let clock = app.executor();
    let (shell, cx) = open(&mut app, a.clone());
    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("A");
    let link = follow(&shell, cx, "target");
    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("B");
    cx.simulate_keystrokes(step_key(Step::Back));
    assert_eq!(caret(&shell, cx), link);
    clock.advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(&a).unwrap(), format!("{a_text}A"));
    assert_eq!(fs::read_to_string(&b).unwrap(), format!("{b_text}B"));
    shell.read_with(cx, |s, _| assert_eq!(s.path.as_path(), a));
}

#[test]
fn the_link_bar_names_a_note_as_following_the_link_finds_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    fs::create_dir_all(root.join(".git")).unwrap();
    let a = root.join("a.org");
    let body = ":PROPERTIES:\n:ID: Root-A\n:END:\n#+title: Alpha\n\nTo [[id:root-a][myself]], to [[id:ROOT-A][me]], and [[file:b.org][b]], [[id:gone][nowhere]].\n";
    fs::write(&a, body).unwrap();
    fs::write(root.join("b.org"), "#+title: Beta\n").unwrap();
    let mut app = app();
    let (shell, cx) = open(&mut app, a);
    for (label, shown) in [
        ("myself", "Alpha"),
        ("me]", "Alpha"),
        ("b]", "Beta"),
        ("nowhere", "No such note"),
    ] {
        let at = body.find(label).unwrap();
        let named = shell.update(cx, |s, cx| {
            s.page.update(cx, |p, cx| {
                p.set_caret(at, cx);
                p.link_destination()
            })
        });
        assert_eq!(named.as_deref(), Some(shown), "{label}");
    }
}

#[test]
fn external_conflict_blocks_overwrite_and_stays_on_note() {
    let dir = tempfile::tempdir().unwrap();
    let (a, _) = notes(
        &real(&dir),
        "See [[id:t][target]].\n",
        "* Target\n:PROPERTIES:\n:ID: t\n:END:\n",
    );
    let mut app = app();
    let (shell, cx) = open(&mut app, a.clone());
    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("local");
    fs::write(&a, "external edit\n").unwrap();
    follow(&shell, cx, "target");
    assert_eq!(fs::read_to_string(&a).unwrap(), "external edit\n");
    shell.read_with(cx, |s, _| {
        assert_eq!(s.path.as_path(), a);
        assert!(
            s.error
                .as_deref()
                .is_some_and(|e| e.contains("changed on disk"))
        );
    });
}

#[test]
fn document_lease_blocks_navigation_and_close_until_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = notes(
        &real(&dir),
        "See [[id:t][target]].\n",
        "* Target\n:PROPERTIES:\n:ID: t\n:END:\n",
    );
    let mut app = app();
    let (shell, cx) = open(&mut app, a.clone());
    let lease = shell.update(cx, |s, cx| {
        let path = s.path.clone();
        s.store.update(cx, |st, cx| st.lease(&path, cx).unwrap())
    });
    follow(&shell, cx, "target");
    shell.read_with(cx, |s, _| assert_eq!(s.path.as_path(), a));
    let can_close = shell.update_in(cx, |s, w, cx| s.request_close(w, cx));
    assert!(!can_close, "a leased document cannot close");

    drop(lease);
    follow(&shell, cx, "target");
    shell.read_with(cx, |s, _| assert_eq!(s.path.as_path(), b));
}

#[test]
fn request_close_flushes_dirty_note_before_closing() {
    let dir = tempfile::tempdir().unwrap();
    let path = real(&dir).join("note.org");
    fs::write(&path, "start").unwrap();
    let mut app = app();
    let (shell, cx) = open(&mut app, path.clone());
    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input(" end");
    assert_eq!(fs::read_to_string(&path).unwrap(), "start");
    let immediate = shell.update_in(cx, |s, w, cx| s.request_close(w, cx));
    assert!(!immediate, "dirty note waits for async flush");
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(&path).unwrap(), "start end");
}

#[test]
fn external_change_auto_reloads_clean_note_and_defers_while_leased() {
    let dir = tempfile::tempdir().unwrap();
    let path = real(&dir).join("note.org");
    fs::write(&path, "line 1\nline 2\n").unwrap();
    let mut app = app();
    let (shell, cx) = open(&mut app, path.clone());
    let page = shell.read_with(cx, |s, _| s.page.clone());
    page.update(cx, |p, cx| p.set_caret("line 1\nli".len(), cx));

    // External edit on a clean note reloads automatically and preserves line/col caret.
    fs::write(&path, "line 1\nline two\n").unwrap();
    shell.update(cx, |s, cx| {
        let ev = runtime::WatchEvent::Changed(vec![path.clone()]);
        s.notebook
            .update(cx, |nb, cx| nb.dispatch_watch_event(&ev, cx));
    });
    cx.run_until_parked();
    assert_eq!(text(&shell, cx), "line 1\nline two\n");
    assert_eq!(caret(&shell, cx), "line 1\nli".len());

    // External edit while a lease is held defers reload until the lease drops.
    let lease = shell.update(cx, |s, cx| {
        let path = s.path.clone();
        s.store.update(cx, |st, cx| st.lease(&path, cx).unwrap())
    });
    fs::write(&path, "line 1\nline three\n").unwrap();
    shell.update(cx, |s, cx| {
        let ev = runtime::WatchEvent::Changed(vec![path.clone()]);
        s.notebook
            .update(cx, |nb, cx| nb.dispatch_watch_event(&ev, cx));
    });
    cx.run_until_parked();
    assert_eq!(text(&shell, cx), "line 1\nline two\n", "held back by lease");

    drop(lease);
    cx.run_until_parked();
    assert_eq!(text(&shell, cx), "line 1\nline three\n");
}

#[test]
fn conflict_actions_reload_from_disk_or_keep_local_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = real(&dir).join("note.org");
    fs::write(&path, "base\n").unwrap();
    let mut app = app();
    let (shell, cx) = open(&mut app, path.clone());

    // Dirty note + external edit enters conflict without clobbering disk.
    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("mine");
    fs::write(&path, "disk\n").unwrap();
    shell.update(cx, |s, cx| {
        let ev = runtime::WatchEvent::Changed(vec![path.clone()]);
        s.notebook
            .update(cx, |nb, cx| nb.dispatch_watch_event(&ev, cx));
    });
    cx.run_until_parked();
    shell.read_with(cx, |s, cx| assert!(s.is_conflict(cx)));

    // Choosing "Keep mine" overwrites disk and clears conflict.
    shell.update(cx, |s, cx| s.keep_mine(cx));
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(&path).unwrap(), "base\nmine");
    shell.read_with(cx, |s, cx| {
        assert!(!s.is_conflict(cx));
        assert_eq!(s.error, None);
    });

    // Trigger conflict again and choose "Reload" to take disk's version.
    cx.simulate_input("!");
    fs::write(&path, "from disk 2\n").unwrap();
    shell.update(cx, |s, cx| {
        let ev = runtime::WatchEvent::Changed(vec![path.clone()]);
        s.notebook
            .update(cx, |nb, cx| nb.dispatch_watch_event(&ev, cx));
    });
    cx.run_until_parked();
    shell.read_with(cx, |s, cx| assert!(s.is_conflict(cx)));

    shell.update(cx, |s, cx| s.reload_from_disk(cx));
    cx.run_until_parked();
    assert_eq!(text(&shell, cx), "from disk 2\n");
    shell.read_with(cx, |s, cx| {
        assert!(!s.is_conflict(cx));
        assert_eq!(s.error, None);
    });
}

#[test]
fn open_or_focus_reuses_existing_window_and_opens_second_for_another_note() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = notes(&real(&dir), "#+title: A\n", "#+title: B\n");
    let ca = runtime::CanonicalPath::resolve(&a).unwrap();
    let cb = runtime::CanonicalPath::resolve(&b).unwrap();
    let app = app();
    app.update(|cx| {
        crate::init(cx);
        crate::open_or_focus(ca.clone(), cx);
    });
    app.run_until_parked();
    app.update(|cx| {
        assert_eq!(cx.windows().len(), 1);
        crate::open_or_focus(ca.clone(), cx);
    });
    app.run_until_parked();
    app.update(|cx| {
        assert_eq!(
            cx.windows().len(),
            1,
            "reuses existing window for same note"
        );
        crate::open_or_focus(cb.clone(), cx);
    });
    app.run_until_parked();
    app.update(|cx| {
        assert_eq!(cx.windows().len(), 2, "opens second window for other note");
        for w in cx.windows() {
            let _ = w.update(cx, |_, window, _| window.remove_window());
        }
    });
    app.run_until_parked();
}

#[test]
fn two_windows_in_the_same_notebook_share_one_index_and_quit_flushes_both() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = notes(&real(&dir), "#+title: A\n", "#+title: B\n");
    let ca = runtime::CanonicalPath::resolve(&a).unwrap();
    let cb = runtime::CanonicalPath::resolve(&b).unwrap();
    let app = app();
    app.update(|cx| {
        crate::init(cx);
        crate::open_or_focus(ca.clone(), cx);
        crate::open_or_focus(cb.clone(), cx);
    });
    app.run_until_parked();
    let (w1, w2) = app.update(|cx| {
        let wins: Vec<_> = cx
            .windows()
            .into_iter()
            .filter_map(|w| w.downcast::<Shell>())
            .collect();
        assert_eq!(wins.len(), 2);
        (wins[0], wins[1])
    });

    // Both windows share the exact same Notebook entity.
    let (idx1, idx2, lease2) = app.update(|cx| {
        let i1 = w1.read_with(cx, |s, _| s.notebook.entity_id()).unwrap();
        let i2 = w2.read_with(cx, |s, _| s.notebook.entity_id()).unwrap();
        let lease = w2
            .update(cx, |s, _, cx| {
                let path = s.path.clone();
                s.store.update(cx, |st, cx| st.lease(&path, cx).unwrap())
            })
            .unwrap();
        (i1, i2, lease)
    });
    assert_eq!(idx1, idx2, "shared NotebookIndex per notebook root");

    // Edit both notes; a lease on window 2 prevents window 1's request_quit from flushing/quitting.
    app.update(|cx| {
        let _ = w1.update(cx, |s, _, cx| {
            s.page.update(cx, |p, cx| {
                p.editor.type_text("A1");
                p.editor.note.revision();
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
    assert_eq!(fs::read_to_string(&a).unwrap(), "#+title: A\n");
    assert_eq!(fs::read_to_string(&b).unwrap(), "#+title: B\n");

    // Dropping window 2's lease lets request_quit flush BOTH windows to disk.
    drop(lease2);
    app.update(|cx| {
        let _ = w1.update(cx, |s, _, cx| s.request_quit(cx));
    });
    app.run_until_parked();
    assert!(fs::read_to_string(&a).unwrap().contains("A1"));
    assert!(fs::read_to_string(&b).unwrap().contains("B1"));

    app.update(|cx| {
        for w in cx.windows() {
            let _ = w.update(cx, |_, window, _| window.remove_window());
        }
    });
    app.run_until_parked();
}
