//! Notebook page file commands.
use super::frame::{Frame, Shown};
use super::notebook_page_tests::{dashboard, notebook, open_first_notebook, shows_notebook};
use super::notebook_tree::NotebookTree;
use super::registry::{recent, set_bin_for_test, set_recent_file_for_test};
use super::tests::{app, real, under};
use gpui::{Entity, TestAppContext, VisualTestContext};
use runtime::{CanonicalPath, WatchEvent};
use std::fs;
use std::path::{Path, PathBuf};

/// Opens the work notebook with `plan.org` recent and selected, and a test trash folder.
pub(super) fn page_on_plan<'a>(
    app: &'a mut TestAppContext,
    root: &Path,
) -> (Entity<Frame>, PathBuf, &'a mut VisualTestContext) {
    let work = notebook(root);
    let plan = under(&work, "meetings/plan.org");
    let file = root.join("recent");
    fs::write(&file, format!("7\t{}\n", plan.display())).unwrap();
    let bin = root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    app.update(|cx| {
        crate::init(cx);
        set_recent_file_for_test(file, cx);
        set_bin_for_test(bin, cx);
    });
    let (frame, cx) = dashboard(app, &work);
    open_first_notebook(cx);
    assert!(shows_notebook(cx));
    let id = runtime::encode_path(&plan);
    let list = with_page(&frame, cx, |p, _| p.list.clone());
    cx.update(|window, cx| {
        list.update(cx, |l, cx| {
            l.select(&id.into(), cx);
            l.focus(window, cx);
        })
    });
    cx.run_until_parked();
    (frame, work, cx)
}

pub(super) fn with_page<R>(
    frame: &Entity<Frame>,
    cx: &mut VisualTestContext,
    f: impl FnOnce(&mut NotebookTree, &mut gpui::Context<NotebookTree>) -> R,
) -> R {
    let tree = frame.read_with(cx, |f, cx| match &f.shown {
        Shown::Notebook(p) => p.read(cx).tree.clone(),
        _ => panic!("the window shows no notebook"),
    });
    tree.update(cx, f)
}

/// Stands in for the file watcher.
pub(super) fn rescan(frame: &Entity<Frame>, cx: &mut VisualTestContext) {
    with_page(frame, cx, |p, cx| {
        p.notebook().clone().update(cx, |nb, cx| {
            nb.dispatch_watch_event(&WatchEvent::Rescan, cx)
        })
    });
    cx.run_until_parked();
}

pub(super) fn error(frame: &Entity<Frame>, cx: &mut VisualTestContext) -> Option<String> {
    with_page(frame, cx, |p, _| p.error.clone())
}

pub(super) fn selected(frame: &Entity<Frame>, cx: &mut VisualTestContext) -> Option<String> {
    with_page(frame, cx, |p, cx| {
        p.list.read(cx).selected(cx).map(|s| s.to_string())
    })
}

#[test]
fn f2_renames_file_in_tree_view_and_title_in_list_view_independently() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    // Tree view is active by default and displays filenames: F2 renames the file without changing `#+title:`.
    cx.simulate_keystrokes("f2");
    cx.simulate_input("Q1 plan");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let renamed = under(&work, "meetings/Q1 plan.org");
    assert!(renamed.exists() && !under(&work, "meetings/plan.org").exists());
    assert!(
        fs::read_to_string(&renamed)
            .unwrap()
            .starts_with("#+title: Quarterly planning\n"),
        "renaming the file leaves #+title: intact"
    );
    assert_eq!(error(&frame, cx), None);
    let kept = cx.update(|_, cx| recent(cx).caret_of(&renamed));
    assert_eq!(kept, Some(7), "the recent notes follow, with the caret");
    assert_eq!(selected(&frame, cx), Some(runtime::encode_path(&renamed)));

    // Switch to List view (displays titles): F2 edits `#+title:` without renaming the file on disk.
    with_page(&frame, cx, |p, cx| p.set_tree(false, cx));
    cx.run_until_parked();
    let id = runtime::encode_path(&renamed);
    with_page(&frame, cx, |p, cx| {
        p.list.update(cx, |l, cx| l.select(&id.into(), cx));
    });
    cx.simulate_keystrokes("f2");
    cx.simulate_input("Q2 roadmap");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(renamed.exists(), "editing title never renames the file");
    assert!(
        fs::read_to_string(&renamed)
            .unwrap()
            .starts_with("#+title: Q2 roadmap\n")
    );
    assert_eq!(error(&frame, cx), None);

    // Even when stem matches title (`standup.org` / `#+title: Standup`), Rename title changes only `#+title:`.
    let standup_id = runtime::encode_path(&under(&work, "meetings/standup.org"));
    with_page(&frame, cx, |p, cx| {
        p.rename_file_only = false;
        p.rename(&standup_id, "Daily standup", cx);
    });
    cx.run_until_parked();
    assert!(
        under(&work, "meetings/standup.org").exists(),
        "no silent filename sync"
    );
    assert_eq!(
        fs::read_to_string(under(&work, "meetings/standup.org")).unwrap(),
        "#+title: Daily standup\n"
    );
}

#[test]
fn a_name_that_will_not_do_says_why_and_leaves_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    let plan_id = runtime::encode_path(&under(&work, "meetings/plan.org"));
    with_page(&frame, cx, |p, cx| {
        p.rename_file_only = true;
        p.rename(&plan_id, "a/b", cx);
    });
    cx.run_until_parked();
    assert!(error(&frame, cx).is_some_and(|e| e.contains("cannot hold")));
    assert!(under(&work, "meetings/plan.org").exists());
    with_page(&frame, cx, |p, cx| {
        p.rename_file_only = true;
        p.rename(&plan_id, "standup", cx);
    });
    cx.run_until_parked();
    assert!(
        error(&frame, cx).is_some_and(|e| e.contains("there already")),
        "nor over another note"
    );
}

#[test]
fn delete_sends_a_note_to_the_trash_and_off_the_recent_notes() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let mut app = app();
    let (_, work, cx) = page_on_plan(&mut app, &root);
    cx.simulate_keystrokes("delete");
    cx.run_until_parked();
    assert!(!under(&work, "meetings/plan.org").exists());
    assert!(under(&root, "bin/plan.org").exists(), "it is in the trash");
    assert!(cx.update(|_, cx| recent(cx).0.is_empty()));
}

#[test]
fn an_open_note_can_be_renamed_moved_and_trashed_with_links_rewritten() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &root);
    // Add an incoming file: link from release.org to meetings/standup.org, and an outgoing link inside standup.org.
    fs::write(
        work.join("release.org"),
        "#+title: Release checklist\nSee [[file:meetings/standup.org][Standup]].\n",
    )
    .unwrap();
    fs::write(
        under(&work, "meetings/standup.org"),
        "#+title: Standup\nBack to [[file:../release.org][Release]].\n",
    )
    .unwrap();
    rescan(&frame, cx);

    // Open standup.org in a second window AND keep it open while renaming & moving!
    let standup = CanonicalPath::resolve(&under(&work, "meetings/standup.org")).unwrap();
    cx.update(|_, cx| crate::open_or_focus(standup, cx));
    cx.run_until_parked();

    // Rename file on the open note moves it on disk, rebinds the open window, and rewrites incoming links!
    let standup_id = runtime::encode_path(&under(&work, "meetings/standup.org"));
    with_page(&frame, cx, |p, cx| {
        p.rename_file_only = true;
        p.rename(&standup_id, "Daily sync", cx);
    });
    cx.run_until_parked();
    let daily = under(&work, "meetings/Daily sync.org");
    assert!(daily.exists() && !under(&work, "meetings/standup.org").exists());
    assert_eq!(error(&frame, cx), None);
    assert!(
        fs::read_to_string(work.join("release.org"))
            .unwrap()
            .contains("[[file:meetings/Daily sync.org][Standup]]"),
        "closed incoming link rewritten"
    );
    let open_path = cx.update(|_, cx| {
        super::registry::all_live_shells(cx)
            .into_iter()
            .map(|(_, s)| s.read(cx).path.as_path().to_path_buf())
            .collect::<Vec<_>>()
    });
    assert_eq!(
        open_path,
        vec![daily.clone()],
        "open window rebound to new path"
    );

    // Moving the open note into hiring/2025 rewrites BOTH incoming AND outgoing relative links!
    let daily_id = runtime::encode_path(&daily);
    with_page(&frame, cx, |p, cx| {
        p.move_row(&daily_id, Some("folder:hiring/2025"), cx)
    });
    cx.run_until_parked();
    let moved = under(&work, "hiring/2025/Daily sync.org");
    assert!(moved.exists() && !daily.exists());
    assert!(
        fs::read_to_string(work.join("release.org"))
            .unwrap()
            .contains("[[file:hiring/2025/Daily sync.org][Standup]]"),
        "incoming link updated after move"
    );
    let open_text = cx.update(|_, cx| {
        super::registry::live_shell_at(&moved, cx)
            .expect("still open at moved path")
            .read(cx)
            .page
            .read(cx)
            .text()
            .to_owned()
    });
    assert!(
        open_text.contains("[[file:../../release.org][Release]]"),
        "outgoing relative link rewritten live in open note: {open_text}"
    );

    // Trashing the open note works cleanly and navigates its window away!
    let moved_id = runtime::encode_path(&moved);
    with_page(&frame, cx, |p, cx| p.trash(&moved_id, cx));
    cx.run_until_parked();
    assert!(!moved.exists());
    assert!(under(&root, "bin/Daily sync.org").exists());
    assert!(cx.update(|_, cx| super::registry::all_live_shells(cx).is_empty()));
}

#[test]
fn a_folder_renamed_takes_its_notes_and_the_recent_notes_follow() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    with_page(&frame, cx, |p, cx| p.rename("folder:meetings", "calls", cx));
    cx.run_until_parked();
    assert!(under(&work, "calls/plan.org").exists() && !work.join("meetings").exists());
    let kept = cx.update(|_, cx| recent(cx).caret_of(&under(&work, "calls/plan.org")));
    assert_eq!(kept, Some(7));
}

#[test]
fn new_note_names_in_place_cancels_on_escape_and_creates_with_title_on_enter() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    let tree = frame.read_with(cx, |f, cx| match &f.shown {
        Shown::Notebook(p) => p.read(cx).tree.clone(),
        _ => unreachable!(),
    });
    // Starting New note and pressing Escape cancels cleanly without creating any file.
    cx.update(|window, cx| tree.update(cx, |p, cx| p.new_note(work.clone(), window, cx)));
    cx.run_until_parked();
    assert_eq!(
        with_page(&frame, cx, |p, cx| p.list.read(cx).editing()).as_deref(),
        Some(super::notebook_commands::NEW_NOTE_ID)
    );
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!work.join("Untitled.org").exists());
    assert_eq!(
        with_page(&frame, cx, |p, _| p.pending_new_note.clone()),
        None
    );

    // Typing a name and pressing Enter creates `<name>.org` with a matching `#+title:` and opens it.
    cx.update(|window, cx| tree.update(cx, |p, cx| p.new_note(work.clone(), window, cx)));
    cx.run_until_parked();
    cx.simulate_input("Sprint plan");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let created = work.join("Sprint plan.org");
    let shown = frame.read_with(cx, |f, cx| {
        f.shell().map(|s| s.read(cx).path.as_path().to_path_buf())
    });
    assert_eq!(shown, Some(created.clone()));
    assert_eq!(
        fs::read_to_string(&created).unwrap(),
        "#+title: Sprint plan\n\n"
    );
}

#[test]
fn copy_link_links_by_id_when_a_note_has_one_and_else_by_its_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &root);
    let release = work.join("release.org");
    fs::write(
        &release,
        ":PROPERTIES:\n:ID: rel-1\n:END:\n#+title: Release checklist\n",
    )
    .unwrap();
    rescan(&frame, cx);
    let copy = |path: &Path, cx: &mut VisualTestContext| {
        let path = path.to_path_buf();
        with_page(&frame, cx, |p, cx| p.copy_link_for_test(&path, cx));
        cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()))
    };
    assert_eq!(
        copy(&release, cx).as_deref(),
        Some("[[id:rel-1][Release checklist]]")
    );
    let plan = copy(&under(&work, "meetings/plan.org"), cx).unwrap();
    assert!(
        plan.starts_with("[[file:")
            && plan.ends_with("meetings/plan.org][Quarterly planning]]")
            && !plan.contains('\\'),
        "{plan}"
    );
}
