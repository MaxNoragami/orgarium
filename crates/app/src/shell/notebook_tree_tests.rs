use super::notebook_commands_tests::{blur, error, page_on_plan, rescan, selected, with_page};
use super::registry::recent;
use super::tests::{app, real, under};
use gpui::VisualTestContext;
use runtime::CanonicalPath;
use std::fs;
use ui_kit::ListEvent;

pub(super) fn tree(frame: &gpui::Entity<super::frame::Frame>, cx: &mut VisualTestContext) {
    with_page(frame, cx, |p, cx| p.set_tree(true, cx));
    cx.run_until_parked();
}

#[test]
fn new_folder_goes_in_the_selected_folder_types_its_name_in_place_and_goes_on_blur() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    tree(&frame, cx);
    let meetings = work.join("meetings");
    with_page(&frame, cx, |p, cx| {
        p.list
            .update(cx, |l, cx| l.select(&"folder:meetings".into(), cx));
    });
    let target = with_page(&frame, cx, |p, cx| p.target_dir(cx));
    assert_eq!(target, meetings, "the selected folder takes what is new");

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

    for leave in ["escape", "blur", "enter"] {
        with_page(&frame, cx, |p, cx| p.new_folder(meetings.clone(), cx));
        cx.run_until_parked();
        rescan(&frame, cx);
        match leave {
            "blur" => blur(cx),
            "enter" => cx.simulate_keystrokes("backspace enter"),
            key => cx.simulate_keystrokes(key),
        }
        cx.run_until_parked();
        assert!(
            !meetings.join("Untitled folder").exists(),
            "{leave} leaves no folder"
        );
        let editing = with_page(&frame, cx, |p, cx| p.list.read(cx).editing());
        assert_eq!(editing, None, "{leave}");
    }
}

#[test]
fn notes_and_folders_move_with_the_recent_notes_and_open_notes_but_not_over_another() {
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

    let open = CanonicalPath::resolve(&under(&work, "meetings/standup.org")).unwrap();
    cx.update(|_, cx| crate::open_or_focus(open, cx));
    cx.run_until_parked();
    fs::create_dir(work.join("archive")).unwrap();
    with_page(&frame, cx, |p, cx| {
        p.move_row("folder:meetings", Some("folder:archive"), cx)
    });
    cx.run_until_parked();
    let moved_open = under(&work, "archive/meetings/standup.org");
    assert!(moved_open.exists() && !work.join("meetings").exists());
    assert!(
        cx.update(|_, cx| super::registry::live_shell_at(&moved_open, cx).is_some()),
        "open note inside moved folder stays open at its new path"
    );
}
