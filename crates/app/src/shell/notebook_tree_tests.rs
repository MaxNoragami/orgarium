//! The notebook page's tree: empty folders, new folders, and moving rows.
use super::notebook_commands_tests::{error, page_on_plan, rescan, selected, with_page};
use super::notebook_page_tests::drawn;
use super::registry::recent;
use super::tests::{app, real, under};
use gpui::VisualTestContext;
use runtime::CanonicalPath;
use std::fs;
use ui_kit::ListEvent;

fn tree(frame: &gpui::Entity<super::frame::Frame>, cx: &mut VisualTestContext) {
    with_page(frame, cx, |p, cx| p.set_tree(true, cx));
    cx.run_until_parked();
}

#[test]
fn the_tree_shows_a_folder_with_no_notes_until_the_filter_asks_for_notes() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    fs::create_dir_all(under(&work, "drafts/old")).unwrap();
    rescan(&frame, cx);
    tree(&frame, cx);
    assert!(drawn(cx, "row-folder:drafts"));
    with_page(&frame, cx, |p, cx| {
        p.list
            .update(cx, |l, cx| l.select(&"folder:drafts/old".into(), cx))
    });
    assert!(
        drawn(cx, "row-folder:drafts/old"),
        "and the empty folder inside it"
    );
    let filter = with_page(&frame, cx, |p, _| p.filter.clone());
    cx.update(|window, cx| filter.update(cx, |f, cx| f.set_value("plan", window, cx)));
    with_page(&frame, cx, |p, cx| p.show(cx));
    assert!(
        !drawn(cx, "row-folder:drafts"),
        "filtered: only folders with notes that match"
    );
    assert!(drawn(cx, "row-folder:meetings"));
}

#[test]
fn new_folder_makes_an_untitled_folder_and_types_its_name_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    let meetings = work.join("meetings");
    let filter = with_page(&frame, cx, |p, _| p.filter.clone());
    cx.update(|window, cx| filter.update(cx, |f, cx| f.set_value("standup", window, cx)));
    with_page(&frame, cx, |p, cx| p.new_folder(meetings.clone(), cx));
    cx.run_until_parked();
    assert!(meetings.join("Untitled folder").is_dir());
    assert_eq!(
        cx.update(|_, cx| filter.read(cx).value().to_string()),
        "",
        "the filter would hide it"
    );
    rescan(&frame, cx);
    let editing = with_page(&frame, cx, |p, cx| p.list.read(cx).editing());
    assert_eq!(editing.as_deref(), Some("folder:meetings/Untitled folder"));
    cx.simulate_input("Q2");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(meetings.join("Q2").is_dir() && !meetings.join("Untitled folder").exists());
    with_page(&frame, cx, |p, cx| p.new_folder(meetings.clone(), cx));
    cx.run_until_parked();
    with_page(&frame, cx, |p, cx| p.new_folder(meetings.clone(), cx));
    cx.run_until_parked();
    assert!(
        meetings.join("Untitled folder 2").is_dir(),
        "the next free name"
    );
}

#[test]
fn a_note_dropped_on_a_folder_moves_there_and_the_recent_notes_follow() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    tree(&frame, cx);
    let plan = runtime::encode_path(&under(&work, "meetings/plan.org"));
    with_page(&frame, cx, |p, cx| {
        p.list.update(cx, |_, cx| {
            cx.emit(ListEvent::Moved {
                id: plan.clone().into(),
                into: Some("folder:hiring/2025".into()),
            })
        })
    });
    cx.run_until_parked();
    let moved = under(&work, "hiring/2025/plan.org");
    assert!(moved.exists() && !under(&work, "meetings/plan.org").exists());
    assert_eq!(cx.update(|_, cx| recent(cx).caret_of(&moved)), Some(7));
    rescan(&frame, cx);
    assert_eq!(selected(&frame, cx), Some(runtime::encode_path(&moved)));
    let id = runtime::encode_path(&moved);
    with_page(&frame, cx, |p, cx| p.move_row(&id, None, cx));
    cx.run_until_parked();
    assert!(work.join("plan.org").exists(), "and to the top");
}

#[test]
fn a_folder_moves_with_its_notes_even_while_a_note_is_open_but_not_over_another() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    with_page(&frame, cx, |p, cx| {
        p.move_row("folder:hiring", Some("folder:meetings"), cx)
    });
    cx.run_until_parked();
    assert!(under(&work, "meetings/hiring/2025/backend.org").exists());
    fs::write(under(&work, "meetings/hiring/standup.org"), "").unwrap();
    let standup = runtime::encode_path(&under(&work, "meetings/standup.org"));
    with_page(&frame, cx, |p, cx| {
        p.move_row(&standup, Some("folder:meetings/hiring"), cx)
    });
    cx.run_until_parked();
    assert!(error(&frame, cx).is_some_and(|e| e.contains("there already")));
    assert!(under(&work, "meetings/standup.org").exists());
    let plan = CanonicalPath::resolve(&under(&work, "meetings/plan.org")).unwrap();
    cx.update(|_, cx| crate::open_or_focus(plan, cx));
    cx.run_until_parked();
    fs::create_dir(work.join("archive")).unwrap();
    with_page(&frame, cx, |p, cx| {
        p.move_row("folder:meetings", Some("folder:archive"), cx)
    });
    cx.run_until_parked();
    let moved_plan = under(&work, "archive/meetings/plan.org");
    assert!(moved_plan.exists() && !work.join("meetings").exists());
    assert!(
        cx.update(|_, cx| super::registry::live_shell_at(&moved_plan, cx).is_some()),
        "open note inside moved folder stays open at its new path"
    );
}

#[test]
fn target_dir_follows_selected_folder_and_expanded_folders_stay_open_across_rename() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    tree(&frame, cx);
    // Select `meetings` folder and verify target_dir points inside it.
    with_page(&frame, cx, |p, cx| {
        p.list
            .update(cx, |l, cx| l.select(&"folder:meetings".into(), cx));
    });
    let dir_target = with_page(&frame, cx, |p, cx| p.target_dir(cx));
    assert_eq!(dir_target, work.join("meetings"));

    // `meetings` was already revealed by selecting `plan.org`, so renaming it keeps it open;
    // also expand collapsed `hiring`, rename it to `recruiting`, and verify it stays open.
    assert!(with_page(&frame, cx, |p, cx| {
        p.list.read(cx).is_expanded("folder:meetings")
    }));
    with_page(&frame, cx, |p, cx| p.rename("folder:meetings", "calls", cx));
    cx.run_until_parked();
    assert!(with_page(&frame, cx, |p, cx| {
        p.list.read(cx).is_expanded("folder:calls")
    }));

    assert!(!with_page(&frame, cx, |p, cx| {
        p.list.read(cx).is_expanded("folder:hiring")
    }));
    let hiring_pos = cx
        .update(|_, cx| ui_kit::Controls::get(cx, "row-folder:hiring"))
        .unwrap();
    cx.simulate_click(hiring_pos.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(with_page(&frame, cx, |p, cx| {
        p.list.read(cx).is_expanded("folder:hiring")
    }));
    with_page(&frame, cx, |p, cx| {
        p.rename("folder:hiring", "recruiting", cx)
    });
    cx.run_until_parked();
    assert!(with_page(&frame, cx, |p, cx| {
        p.list.read(cx).is_expanded("folder:recruiting")
    }));
    assert!(drawn(cx, "row-folder:recruiting/2025"));
}
