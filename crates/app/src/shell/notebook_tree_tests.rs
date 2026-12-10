use super::notebook_commands_tests::{
    blur, error, page_on_plan, rescan, selected, with_page, with_page_in,
};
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

fn put(
    frame: &gpui::Entity<super::frame::Frame>,
    held: Option<(&str, bool)>,
    into: Option<&str>,
    answer: Option<&str>,
    cx: &mut VisualTestContext,
) -> bool {
    if let Some((id, cut)) = held {
        with_page(frame, cx, |p, cx| p.hold(id, cut, cx));
    }
    with_page_in(frame, cx, |p, w, cx| p.paste(into, w, cx));
    cx.run_until_parked();
    let asked = cx.has_pending_prompt();
    if let Some(answer) = answer {
        cx.simulate_prompt_answer(answer);
        cx.run_until_parked();
    }
    asked
}

#[test]
fn notes_and_folders_cut_or_copied_paste_once_never_into_or_over_themselves() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    tree(&frame, cx);
    let release = work.join("release.org");
    fs::write(&release, ":PROPERTIES:\n:ID: first\n:END:\n#+title: R\n").unwrap();
    fs::create_dir_all(work.join("hiring/hiring")).unwrap();
    rescan(&frame, cx);
    let id = |rel: &str| runtime::encode_path(&rel.split('/').fold(work.clone(), |p, c| p.join(c)));
    let copy = |rel: &str| Some((id(rel), false));
    let cut = |rel: &str, folder: bool| {
        Some((
            if folder {
                format!("folder:{rel}")
            } else {
                id(rel)
            },
            true,
        ))
    };
    let rows = [
        (
            "a copy into a free name",
            copy("release.org"),
            Some("folder:hiring".to_owned()),
            None,
            false,
            vec!["hiring/release.org", "release.org"],
            vec![],
        ),
        (
            "Keep both",
            copy("release.org"),
            Some("folder:hiring".to_owned()),
            Some("Keep both"),
            true,
            vec!["hiring/release 2.org"],
            vec![],
        ),
        (
            "Replace",
            copy("release.org"),
            Some("folder:hiring".to_owned()),
            Some("Replace"),
            true,
            vec!["hiring/release.org"],
            vec!["hiring/release 3.org"],
        ),
        (
            "Cancel",
            copy("release.org"),
            Some("folder:hiring".to_owned()),
            Some("Cancel"),
            true,
            vec![],
            vec!["hiring/release 3.org"],
        ),
        (
            "beside itself",
            copy("release.org"),
            Some(id("release.org")),
            None,
            false,
            vec!["release 2.org"],
            vec![],
        ),
        (
            "into itself",
            cut("hiring", true),
            Some("folder:hiring/2025".to_owned()),
            None,
            false,
            vec!["hiring/2025/backend.org"],
            vec!["hiring/2025/hiring"],
        ),
        (
            "over the folder that holds it",
            cut("hiring/hiring", true),
            Some(id("release.org")),
            None,
            false,
            vec!["hiring/hiring"],
            vec![],
        ),
        (
            "a cut",
            cut("meetings/plan.org", false),
            Some("folder:hiring".to_owned()),
            None,
            false,
            vec!["hiring/plan.org"],
            vec!["meetings/plan.org"],
        ),
        (
            "a cut pastes once",
            None,
            Some("folder:meetings".to_owned()),
            None,
            false,
            vec!["hiring/plan.org"],
            vec!["meetings/plan.org"],
        ),
    ];
    for (case, held, into, answer, asks, made, absent) in rows {
        let held = held.as_ref().map(|(id, cut)| (id.as_str(), *cut));
        assert_eq!(
            put(&frame, held, into.as_deref(), answer, cx),
            asks,
            "{case}: asked"
        );
        for rel in made {
            assert!(work.join(rel).exists(), "{case}: {rel} is there");
        }
        for rel in absent {
            assert!(!work.join(rel).exists(), "{case}: {rel} is not");
        }
    }
    let copied = fs::read_to_string(work.join("hiring/release.org")).unwrap();
    assert!(!copied.contains("first"), "a copy gets a new ID: {copied}");
    let bin = real(&dir).join("bin");
    assert_eq!(
        fs::read_dir(&bin).unwrap().count(),
        1,
        "Replace trashed the one there"
    );

    let release = id("release.org");
    let held = Some((release.as_str(), false));
    put(&frame, held, Some("folder:hiring"), Some("Rename"), cx);
    rescan(&frame, cx);
    let editing = with_page(&frame, cx, |p, cx| p.list.read(cx).editing());
    assert_eq!(
        editing.as_deref(),
        Some(id("hiring/release 3.org").as_str()),
        "Rename names it in place"
    );
    cx.simulate_keystrokes("escape");

    let plan = id("hiring/plan.org");
    with_page(&frame, cx, |p, cx| p.hold(&plan, true, cx));
    with_page(&frame, cx, |p, cx| {
        p.move_row(&plan, Some("folder:meetings"), cx)
    });
    cx.run_until_parked();
    put(&frame, None, Some("folder:hiring/2025"), None, cx);
    assert!(
        work.join("hiring/2025/plan.org").exists(),
        "the clip follows a move"
    );

    with_page(&frame, cx, |p, cx| p.hold(&id("release 2.org"), true, cx));
    fs::remove_file(work.join("release 2.org")).unwrap();
    put(&frame, None, Some("folder:meetings"), None, cx);
    assert!(!work.join("meetings/release 2.org").exists());
    let gone = error(&frame, cx).unwrap_or_default();
    assert!(
        gone.contains("release 2.org"),
        "a source gone says so: {gone}"
    );

    let personal = real(&dir).join("personal");
    fs::create_dir_all(&personal).unwrap();
    with_page(&frame, cx, |p, cx| p.hold(&id("release.org"), false, cx));
    cx.update(|_, cx| {
        let tabs = vec![
            super::tests::folder(work.clone()),
            super::tests::folder(personal.clone()),
        ];
        super::registry::set_config(
            runtime::Config {
                tabs,
                ..Default::default()
            },
            cx,
        );
    });
    cx.update(|window, cx| {
        frame.update(cx, |f, cx| {
            f.show_notebook_page(personal.clone(), window, cx)
        })
    });
    cx.run_until_parked();
    put(&frame, None, None, None, cx);
    let refused = error(&frame, cx).unwrap_or_default();
    assert!(
        refused.contains("notebook"),
        "another notebook refuses it: {refused}"
    );
    let there = fs::read_dir(&personal).unwrap().count();
    assert_eq!(there, 0, "and makes nothing there");
}
