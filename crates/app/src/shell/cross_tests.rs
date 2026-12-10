use super::notebook_commands_tests::{page_on_plan, rescan, with_page};
use super::paste_tests::{COPY, CUT, Frame, held_on, keys_on, put, row_id};
use super::tests::{app, real};
use gpui::VisualTestContext;
use std::fs;
use std::path::Path;

struct Cross {
    case: &'static str,
    name: &'static str,
    keys: &'static str,
    answer: Option<&'static str>,
    asked: Option<&'static str>,
    stays: bool,
    lands: bool,
}

const BREAKS: Option<&str> = Some("1 link will break");

const CROSS: [Cross; 6] = [
    Cross {
        case: "a copy no link reaches",
        name: "lone.org",
        keys: COPY,
        answer: None,
        asked: None,
        stays: true,
        lands: true,
    },
    Cross {
        case: "a move no link reaches",
        name: "alone.org",
        keys: CUT,
        answer: None,
        asked: None,
        stays: false,
        lands: true,
    },
    Cross {
        case: "a copy whose link breaks",
        name: "cited.org",
        keys: COPY,
        answer: Some("Copy anyway"),
        asked: BREAKS,
        stays: true,
        lands: true,
    },
    Cross {
        case: "Cancel",
        name: "linked.org",
        keys: CUT,
        answer: Some("Cancel"),
        asked: BREAKS,
        stays: true,
        lands: false,
    },
    Cross {
        case: "a name taken there",
        name: "lone.org",
        keys: COPY,
        answer: Some("Keep both"),
        asked: Some("lone.org is there already"),
        stays: true,
        lands: true,
    },
    Cross {
        case: "Move anyway",
        name: "linked.org",
        keys: CUT,
        answer: Some("Move anyway"),
        asked: BREAKS,
        stays: false,
        lands: true,
    },
];

fn show(frame: &Frame, root: &Path, cx: &mut VisualTestContext) {
    let root = root.to_path_buf();
    cx.update(|window, cx| frame.update(cx, |f, cx| f.show_notebook_page(root, window, cx)));
    cx.run_until_parked();
}

fn track(roots: &[&Path], cx: &mut VisualTestContext) {
    let tabs = roots
        .iter()
        .map(|r| super::tests::folder(r.to_path_buf()))
        .collect();
    cx.update(|_, cx| {
        super::registry::set_config(
            runtime::Config {
                tabs,
                ..Default::default()
            },
            cx,
        )
    });
}

#[test]
fn a_paste_into_another_notebook_asks_only_when_links_break_and_leaves_them_as_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    let personal = real(&dir).join("personal");
    fs::create_dir_all(&personal).unwrap();
    let links = "[[file:lone.org]]\n";
    for (name, text) in [
        ("lone.org", ""),
        ("alone.org", ""),
        ("linked.org", links),
        ("cited.org", links),
    ] {
        fs::write(work.join(name), text).unwrap();
    }
    rescan(&frame, cx);
    track(&[&work, &personal], cx);
    show(&frame, &personal, cx);
    let inbox = with_page(&frame, cx, |p, _| p.inbox.clone());
    for row in CROSS {
        show(&frame, &work, cx);
        keys_on(&frame, Some(&row_id(&work, row.name)), row.keys, cx);
        show(&frame, &personal, cx);
        let asked = put(&frame, None, None, row.answer, cx).map(|(m, _)| m);
        assert_eq!(asked.as_deref(), row.asked, "{}", row.case);
        assert_eq!(
            work.join(row.name).exists(),
            row.stays,
            "{}: the one held",
            row.case
        );
        assert_eq!(
            inbox.join(row.name).exists(),
            row.lands,
            "{}: the other notebook",
            row.case
        );
    }
    assert!(
        inbox.join("lone 2.org").exists(),
        "Keep both in the other notebook"
    );
    for name in ["linked.org", "cited.org"] {
        let text = fs::read_to_string(inbox.join(name)).unwrap();
        assert_eq!(text, links, "{name}: its links are left as written");
    }
    show(&frame, &work, cx);
    keys_on(&frame, Some(&row_id(&work, "lone.org")), COPY, cx);
    show(&frame, &personal, cx);
    let mine = row_id(&inbox, "lone.org");
    assert!(held_on(&frame, &mine, cx), "held");
    track(&[&personal], cx);
    assert!(
        !held_on(&frame, &mine, cx),
        "and let go when its notebook's tab is removed"
    );
}
