//! The sidebar beside a note: its notebook's tree, opening notes in the window, and its keys.
use super::Shell;
use super::frame::{Frame, Shown};
use super::header::Control;
use super::nav_tests::focused;
use super::notebook_page_tests::{drawn, notebook};
use super::tests::{app, folder, frame, open, real, step_key};
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use std::path::{Path, PathBuf};
use ui_kit::Controls;

/// `plan.org` of the work notebook, open in a window 980 px wide, with the sidebar shown by Ctrl+\.
fn plan_with_sidebar<'a>(
    app: &'a mut TestAppContext,
    root: &Path,
) -> (Entity<Shell>, PathBuf, &'a mut VisualTestContext) {
    let work = notebook(root);
    app.update(|cx| {
        crate::init(cx);
        super::registry::set_listed(vec![folder(work.clone())], cx);
    });
    let (shell, cx) = open(app, work.join("meetings/plan.org"));
    cx.simulate_resize(size(px(980.), px(760.)));
    // Focus leaves a list only in the window that has the keys, as on a desktop.
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    assert!(
        !drawn(cx, "sidebar-row-folder:meetings"),
        "the tests start with it closed"
    );
    cx.simulate_keystrokes(toggle());
    (shell, work, cx)
}

fn toggle() -> &'static str {
    if cfg!(target_os = "macos") {
        "cmd-\\"
    } else {
        "ctrl-\\"
    }
}

fn row(path: &Path) -> String {
    format!("sidebar-row-{}", runtime::encode_path(path))
}

fn shown(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> PathBuf {
    shell.read_with(cx, |s, _| s.path.as_path().to_path_buf())
}

fn selected(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let frame = frame(cx);
    cx.update(|_, cx| {
        let side = frame.read(cx).sidebar.clone()?;
        let list = side.read(cx).list.clone();
        list.read(cx).selected(cx).map(|s| s.to_string())
    })
}

fn click(cx: &mut VisualTestContext, name: &str) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let at = cx.update(|_, cx| Controls::get(cx, name)).unwrap();
    cx.simulate_click(at.center(), Modifiers::none());
    cx.run_until_parked();
}

#[test]
fn the_sidebar_shows_the_note_s_notebook_with_the_note_selected_and_hides_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (_, work, cx) = plan_with_sidebar(&mut app, &real(&dir));
    assert!(drawn(cx, "sidebar-row-folder:meetings"));
    assert!(drawn(cx, "sidebar-row-folder:hiring"));
    assert!(
        drawn(cx, &row(&work.join("meetings/plan.org"))),
        "its folder open"
    );
    assert!(
        !drawn(cx, "sidebar-column-0"),
        "titles only, with no column titles"
    );
    assert_eq!(
        selected(cx),
        Some(runtime::encode_path(&work.join("meetings/plan.org")))
    );
    assert!(drawn(cx, "sidebar"), "and its toggle in the header");
    cx.simulate_keystrokes(toggle());
    assert!(!drawn(cx, "sidebar-row-folder:meetings"));
    cx.simulate_keystrokes(toggle());
    cx.simulate_resize(size(px(600.), px(760.)));
    assert!(
        !drawn(cx, "sidebar-row-folder:meetings"),
        "a narrow window shows the note alone"
    );
}

#[test]
fn a_click_opens_a_note_in_the_window_and_back_returns_with_the_selection() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (shell, work, cx) = plan_with_sidebar(&mut app, &real(&dir));
    let release = work.join("release.org");
    click(cx, &row(&release));
    assert_eq!(shown(&shell, cx), release);
    assert_eq!(selected(cx), Some(runtime::encode_path(&release)));
    cx.simulate_keystrokes(step_key(super::history::Step::Back));
    cx.run_until_parked();
    assert_eq!(shown(&shell, cx), work.join("meetings/plan.org"));
    assert_eq!(
        selected(cx),
        Some(runtime::encode_path(&work.join("meetings/plan.org")))
    );
}

#[test]
fn new_note_in_the_sidebar_opens_in_the_window_and_the_name_opens_the_page() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (shell, work, cx) = plan_with_sidebar(&mut app, &real(&dir));
    click(cx, "sidebar-new-note");
    assert_eq!(shown(&shell, cx), work.join("Untitled.org"));
    click(cx, "sidebar-notebook");
    let page = frame(cx).read_with(cx, |f: &Frame, cx| match &f.shown {
        Shown::Notebook(p) => Some((p.read(cx).root.clone(), p.read(cx).tree)),
        _ => None,
    });
    assert_eq!(page, Some((work, true)), "the notebook's page, as a tree");
}

#[test]
fn f6_goes_from_the_note_to_the_sidebar_to_the_header_and_back() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (shell, work, cx) = plan_with_sidebar(&mut app, &real(&dir));
    let plan = work.join("meetings/plan.org");
    let frame = frame(cx);
    let in_sidebar = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| frame.read(cx).sidebar_has_keys(window, cx))
    };
    cx.simulate_keystrokes("f6");
    assert!(in_sidebar(cx));
    cx.simulate_keystrokes("down");
    assert_ne!(selected(cx), Some(runtime::encode_path(&plan)));
    cx.simulate_keystrokes("f6");
    assert!(!in_sidebar(cx));
    assert_eq!(
        selected(cx),
        Some(runtime::encode_path(&plan)),
        "leaving, the selection goes back to the note shown"
    );
    assert_eq!(
        focused(&shell, cx),
        Some(Control::Home),
        "the first button that works"
    );
    cx.simulate_keystrokes("f6");
    assert_eq!(focused(&shell, cx), None);
    let page = cx.update(|window, cx| {
        let page = shell.read(cx).page.clone();
        gpui::Focusable::focus_handle(page.read(cx), cx).is_focused(window)
    });
    assert!(page, "back on the note");
}
