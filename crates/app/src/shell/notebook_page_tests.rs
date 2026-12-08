//! A notebook's page: reached from the dashboard, its notes by folder and tag, the filter, the tree, and Back to it.
use super::frame::{Frame, Shown};
use super::history::Step;
use super::notebook_tree::{Note, matches};
use super::tests::{app, folder, frame, real, step_key, under};
use gpui::{Entity, TestAppContext, VisualTestContext, px, size};
use std::fs;
use std::path::{Path, PathBuf};
use ui_kit::Controls;

/// A notebook in `root` named Work: a note at its top, two in `meetings`, and one in `hiring/2025`.
pub(super) fn notebook(root: &Path) -> PathBuf {
    let work = root.join("work");
    let write = |rel: &str, text: &str| {
        let path = work.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    write(
        "release.org",
        "#+title: Release checklist\n#+filetags: :release:\n",
    );
    write(
        "meetings/plan.org",
        "#+title: Quarterly planning\n#+filetags: :planning:q1:\n",
    );
    write("meetings/standup.org", "#+title: Standup\n");
    write(
        "hiring/2025/backend.org",
        "#+title: Interview notes\n#+filetags: :hiring:\n",
    );
    work
}

/// A dashboard window, with `work` listed in the config as Work.
pub(super) fn dashboard<'a>(
    app: &'a mut TestAppContext,
    work: &Path,
) -> (Entity<Frame>, &'a mut VisualTestContext) {
    let listed = runtime::ListedNotebook {
        name: Some("Work".into()),
        ..folder(work.to_path_buf())
    };
    app.update(|cx| {
        crate::init(cx);
        super::registry::set_listed(vec![listed], cx);
    });
    let (frame, cx) = app.add_window_view(Frame::dashboard);
    cx.simulate_resize(size(px(980.), px(760.)));
    cx.run_until_parked();
    (frame, cx)
}

/// The page the window shows: its notes, sorted as listed, by title, folder, and tags.
pub(super) fn page(cx: &mut VisualTestContext) -> Vec<(String, String, Vec<String>)> {
    let frame = frame(cx);
    cx.update(|_, cx| {
        let Shown::Notebook(p) = &frame.read(cx).shown else {
            panic!("the window shows no notebook");
        };
        let mut notes = p.read(cx).tree.read(cx).notes.clone();
        notes.sort_by(|a, b| a.title.cmp(&b.title));
        notes
            .into_iter()
            .map(|n| (n.title, n.folder, n.tags))
            .collect()
    })
}

pub(super) fn shows_notebook(cx: &mut VisualTestContext) -> bool {
    let frame = frame(cx);
    cx.update(|_, cx| matches!(frame.read(cx).shown, Shown::Notebook(_)))
}

pub(super) fn drawn(cx: &mut VisualTestContext, name: &str) -> bool {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|_, cx| Controls::get(cx, name)).is_some()
}

/// Open the first listed notebook's page.
pub(super) fn open_first_notebook(cx: &mut VisualTestContext) {
    let frame = frame(cx);
    cx.update(|window, cx| {
        let root = super::registry::listed(cx)[0].clone();
        frame.update(cx, |f, cx| f.show_notebook_page(root, window, cx))
    });
    cx.run_until_parked();
}

#[test]
fn a_listed_notebook_s_page_shows_each_note_s_folder_inside_it_and_its_tags() {
    let dir = tempfile::tempdir().unwrap();
    let work = notebook(&real(&dir));
    let mut app = app();
    let (_, cx) = dashboard(&mut app, &work);
    let tab = format!(
        "tab-{}",
        runtime::encode_path(&runtime::canonicalize(&work).unwrap())
    );
    assert!(drawn(cx, &tab), "the spine has the notebook's tab");
    open_first_notebook(cx);
    assert!(shows_notebook(cx));
    let tags = |t: &[&str]| t.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(
        page(cx),
        [
            (
                "Interview notes".into(),
                "hiring/2025".into(),
                tags(&["hiring"])
            ),
            (
                "Quarterly planning".into(),
                "meetings".into(),
                tags(&["planning", "q1"])
            ),
            ("Release checklist".into(), "".into(), tags(&["release"])),
            ("Standup".into(), "meetings".into(), tags(&[])),
        ]
    );
}

#[test]
fn the_filter_keeps_notes_by_words_of_their_title_and_by_tag() {
    let note = |title: &str, tags: &[&str]| Note {
        path: PathBuf::from(format!("/n/{title}.org")),
        title: title.into(),
        titled: false,
        folder: String::new(),
        tags: tags.iter().map(|t| t.to_string()).collect(),
        id: None,
    };
    let plan = note("Quarterly planning", &["planning", "q1"]);
    assert!(matches(&plan, ""));
    assert!(matches(&plan, "plan"));
    assert!(matches(&plan, "QUARTER plan"), "every word, any case");
    assert!(matches(&plan, "#q1"));
    assert!(
        matches(&plan, "#plan quarterly"),
        "a tag by its start, with a word"
    );
    assert!(!matches(&plan, "#release"));
    assert!(!matches(&plan, "standup"));
    let renamed_file = Note {
        path: PathBuf::from("/n/q1-notes.org"),
        ..plan
    };
    assert!(
        matches(&renamed_file, "q1-notes"),
        "filter matches filenames too"
    );
}

#[test]
fn a_page_opens_as_the_tree_which_drops_the_folder_column_and_the_list_shows_it() {
    let dir = tempfile::tempdir().unwrap();
    let work = notebook(&real(&dir));
    let mut app = app();
    let (_, cx) = dashboard(&mut app, &work);
    open_first_notebook(cx);
    assert!(drawn(cx, "row-folder:meetings"), "it opens as the tree");
    assert!(drawn(cx, "row-folder:hiring"));
    assert!(!drawn(cx, "column-3"), "with three columns");
    let list = cx.update(|_, cx| Controls::get(cx, "view-list")).unwrap();
    cx.simulate_click(list.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(drawn(cx, "column-3"), "the list has four");
    assert!(!drawn(cx, "row-folder:meetings"));
}

#[test]
fn back_from_a_note_returns_to_the_page_with_its_filter_and_selection() {
    let dir = tempfile::tempdir().unwrap();
    let work = notebook(&real(&dir));
    let mut app = app();
    let (frame, cx) = dashboard(&mut app, &work);
    open_first_notebook(cx);
    let list = cx.update(|_, cx| Controls::get(cx, "view-list")).unwrap();
    cx.simulate_click(list.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    let tree = frame.read_with(cx, |f, cx| match &f.shown {
        Shown::Notebook(p) => p.read(cx).tree.clone(),
        _ => unreachable!(),
    });
    let filter = tree.read_with(cx, |t, _| t.filter.clone());
    cx.update(|window, cx| filter.update(cx, |f, cx| f.set_value("#planning", window, cx)));
    tree.update(cx, |t, cx| t.show(cx));
    let list = tree.read_with(cx, |t, _| t.list.clone());
    let plan = runtime::encode_path(&under(&work, "meetings/plan.org"));
    cx.update(|window, cx| {
        list.update(cx, |l, cx| {
            l.select(&plan.clone().into(), cx);
            l.focus(window, cx);
        })
    });
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let shown = |cx: &mut VisualTestContext| {
        frame.read_with(cx, |f, cx| {
            f.shell().map(|s| s.read(cx).path.as_path().to_path_buf())
        })
    };
    assert_eq!(shown(cx), Some(under(&work, "meetings/plan.org")));
    cx.simulate_keystrokes(step_key(Step::Back));
    cx.run_until_parked();
    assert!(shows_notebook(cx));
    let (filter, selected) = frame.read_with(cx, |f, cx| {
        let Shown::Notebook(p) = &f.shown else {
            unreachable!()
        };
        let p = p.read(cx).tree.read(cx);
        (
            p.filter.read(cx).value().to_string(),
            p.list.read(cx).selected(cx),
        )
    });
    assert_eq!(filter, "#planning");
    let plan = runtime::encode_path(&under(&work, "meetings/plan.org"));
    assert_eq!(selected.as_deref(), Some(plan.as_str()));
    cx.simulate_keystrokes(step_key(Step::Back));
    cx.run_until_parked();
    assert!(
        !shows_notebook(cx) && shown(cx).is_none(),
        "and Back again to the dashboard"
    );
}

#[test]
fn a_folder_added_from_the_spine_is_listed_in_the_config_and_its_page_shows() {
    let dir = tempfile::tempdir().unwrap();
    let work = notebook(&real(&dir));
    let config = runtime::ConfigFile {
        path: under(&real(&dir), "config/config.toml"),
        home: Some(real(&dir)),
    };
    let mut app = app();
    app.update(|cx| {
        crate::init(cx);
        super::registry::set_config_file_for_test(config.clone(), cx);
    });
    let (frame, cx) = app.add_window_view(Frame::dashboard);
    cx.run_until_parked();
    cx.update(|window, cx| frame.update(cx, |f, cx| f.list_folder(work.clone(), window, cx)));
    cx.run_until_parked();
    let listed: Vec<_> = config
        .load()
        .unwrap()
        .notebooks
        .into_iter()
        .map(|n| n.path)
        .collect();
    assert_eq!(listed, std::slice::from_ref(&work), "the config lists it");
    assert!(shows_notebook(cx), "and its page shows");
    assert_eq!(page(cx).len(), 4);
    cx.simulate_keystrokes(step_key(Step::Back));
    cx.run_until_parked();
    let tab = format!("tab-{}", runtime::encode_path(&work));
    assert!(
        drawn(cx, &tab),
        "and Back, on the dashboard, the spine has its tab"
    );
}
