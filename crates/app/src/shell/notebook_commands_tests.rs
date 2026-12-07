//! Notebook page file commands.
use super::frame::{Frame, Shown};
use super::notebook_page_tests::{dashboard, notebook, open_first_notebook, shows_notebook};
use super::notebook_tree::NotebookTree;
use super::registry::{recent, set_bin_for_test, set_recent_file_for_test};
use super::tests::{app, real};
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
    let plan = work.join("meetings/plan.org");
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
fn f2_renames_synced_title_and_file_while_unsynced_edits_title_only_and_rename_file_moves_disk() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    // `plan.org` has `#+title: Quarterly planning` (stem != title): F2 edits `#+title:` only.
    cx.simulate_keystrokes("f2");
    cx.simulate_input("Q2 roadmap");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(
        work.join("meetings/plan.org").exists(),
        "unsynced filename stays"
    );
    assert!(
        fs::read_to_string(work.join("meetings/plan.org"))
            .unwrap()
            .starts_with("#+title: Q2 roadmap\n")
    );
    assert_eq!(error(&frame, cx), None);

    // Explicit "Rename file" renames `plan.org` -> `Q1 plan.org` without changing `#+title:`.
    let plan_id = runtime::encode_path(&work.join("meetings/plan.org"));
    with_page(&frame, cx, |p, cx| {
        p.rename_file_only = true;
        p.rename(&plan_id, "Q1 plan", cx);
    });
    cx.run_until_parked();
    let renamed = work.join("meetings/Q1 plan.org");
    assert!(renamed.exists() && !work.join("meetings/plan.org").exists());
    assert!(
        fs::read_to_string(&renamed)
            .unwrap()
            .starts_with("#+title: Q2 roadmap\n")
    );
    let kept = cx.update(|_, cx| recent(cx).caret_of(&renamed));
    assert_eq!(kept, Some(7), "the recent notes follow, with the caret");
    assert_eq!(selected(&frame, cx), Some(runtime::encode_path(&renamed)));

    // `standup.org` has `#+title: Standup` (stem matches title): F2 syncs BOTH title and file.
    let standup_id = runtime::encode_path(&work.join("meetings/standup.org"));
    with_page(&frame, cx, |p, cx| {
        p.rename(&standup_id, "Daily standup", cx)
    });
    cx.run_until_parked();
    let synced = work.join("meetings/Daily standup.org");
    assert!(synced.exists() && !work.join("meetings/standup.org").exists());
    assert_eq!(
        fs::read_to_string(&synced).unwrap(),
        "#+title: Daily standup\n"
    );
}

#[test]
fn a_name_that_will_not_do_says_why_and_leaves_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    let plan_id = runtime::encode_path(&work.join("meetings/plan.org"));
    with_page(&frame, cx, |p, cx| {
        p.rename_file_only = true;
        p.rename(&plan_id, "a/b", cx);
    });
    cx.run_until_parked();
    assert!(error(&frame, cx).is_some_and(|e| e.contains("cannot hold")));
    assert!(work.join("meetings/plan.org").exists());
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
    assert!(!work.join("meetings/plan.org").exists());
    assert!(root.join("bin/plan.org").exists(), "it is in the trash");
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
        work.join("meetings/standup.org"),
        "#+title: Standup\nBack to [[file:../release.org][Release]].\n",
    )
    .unwrap();
    rescan(&frame, cx);

    // Open standup.org in a second window AND keep it open while renaming & moving!
    let standup = CanonicalPath::resolve(&work.join("meetings/standup.org")).unwrap();
    cx.update(|_, cx| crate::open_or_focus(standup, cx));
    cx.run_until_parked();

    // Synced F2 rename of the open note updates #+title:, renames the file, rebinds the open window, and rewrites links!
    let standup_id = runtime::encode_path(&work.join("meetings/standup.org"));
    with_page(&frame, cx, |p, cx| p.rename(&standup_id, "Daily sync", cx));
    cx.run_until_parked();
    let daily = work.join("meetings/Daily sync.org");
    assert!(daily.exists() && !work.join("meetings/standup.org").exists());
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
    let moved = work.join("hiring/2025/Daily sync.org");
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
    assert!(root.join("bin/Daily sync.org").exists());
    assert!(cx.update(|_, cx| super::registry::all_live_shells(cx).is_empty()));
}

#[test]
fn a_folder_renamed_takes_its_notes_and_the_recent_notes_follow() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    with_page(&frame, cx, |p, cx| p.rename("folder:meetings", "calls", cx));
    cx.run_until_parked();
    assert!(work.join("calls/plan.org").exists() && !work.join("meetings").exists());
    let kept = cx.update(|_, cx| recent(cx).caret_of(&work.join("calls/plan.org")));
    assert_eq!(kept, Some(7));
}

#[test]
fn new_note_starts_an_untitled_note_with_title_and_opens_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    with_page(&frame, cx, |p, cx| p.new_note(work.clone(), cx));
    cx.run_until_parked();
    let shown = frame.read_with(cx, |f, cx| {
        f.shell().map(|s| s.read(cx).path.as_path().to_path_buf())
    });
    assert_eq!(shown, Some(work.join("Untitled.org")));
    assert_eq!(
        fs::read_to_string(work.join("Untitled.org")).unwrap(),
        "#+title: Untitled\n\n"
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
    let plan = copy(&work.join("meetings/plan.org"), cx).unwrap();
    assert!(
        plan.starts_with("[[file:") && plan.ends_with("meetings/plan.org][Quarterly planning]]"),
        "{plan}"
    );
}
