use super::notebook_commands_tests::{error, page_on_plan, rescan, with_page, with_page_in};
use super::notebook_tree_tests::tree;
use super::tests::{app, real};
use gpui::VisualTestContext;
use std::fs;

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

fn cut_shown(cx: &mut VisualTestContext) -> Vec<String> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let shown = cx.update(|_, cx| cx.global::<ui_kit::Controls>().shown.clone());
    let cut = shown.iter().filter(|n| n.starts_with("cut-"));
    cut.map(|n| n.to_string()).collect()
}

#[test]
fn a_cut_row_is_greyed_a_cut_folder_closes_and_escape_lets_it_go() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    tree(&frame, cx);
    let open = |cx: &mut VisualTestContext| {
        with_page(&frame, cx, |p, cx| {
            p.list.read(cx).is_expanded("folder:hiring")
        })
    };
    let inside: gpui::SharedString = "folder:hiring/2025".into();
    with_page(&frame, cx, |p, cx| {
        p.list.update(cx, |l, cx| l.select(&inside, cx))
    });
    assert!(open(cx));
    with_page(&frame, cx, |p, cx| p.hold("folder:hiring", true, cx));
    assert_eq!(cut_shown(cx), ["cut-folder:hiring"]);
    assert!(!open(cx), "a cut folder closes");
    with_page_in(&frame, cx, |p, w, cx| {
        p.list.update(cx, |l, cx| l.focus(w, cx))
    });
    cx.simulate_keystrokes("escape");
    assert!(
        !cx.update(|_, cx| super::paste::holds(cx)),
        "Escape lets go"
    );
    assert_eq!(cut_shown(cx), Vec::<String>::new());

    let plan = runtime::encode_path(&work.join("meetings").join("plan.org"));
    with_page(&frame, cx, |p, cx| p.hold(&plan, true, cx));
    assert_eq!(
        cut_shown(cx),
        [format!("cut-{plan}")],
        "a cut note is greyed"
    );
    with_page(&frame, cx, |p, cx| p.hold(&plan, false, cx));
    assert_eq!(cut_shown(cx), Vec::<String>::new(), "a copy is not");
}
