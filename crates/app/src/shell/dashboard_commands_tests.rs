//! The dashboard's recent notes' commands, and a notebook's tab's.
use super::frame::Frame;
use super::registry::{recent, set_config_file_for_test, set_recent_file_for_test};
use super::tests::{app, real, under};
use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, px, size};
use runtime::{ConfigFile, load_recent};
use std::fs;
use std::path::{Path, PathBuf};
use ui_kit::Controls;

/// A dashboard with two recent notes and a `work` notebook in a test config.
fn dashboard<'a>(
    app: &'a mut TestAppContext,
    root: &Path,
) -> (Entity<Frame>, ConfigFile, &'a mut VisualTestContext) {
    let work = root.join("work");
    fs::create_dir_all(&work).unwrap();
    let (a, b) = (work.join("a.org"), work.join("b.org"));
    fs::write(&a, "#+title: Alpha\n").unwrap();
    fs::write(&b, "#+title: Beta\n").unwrap();
    let recent = root.join("recent");
    fs::write(&recent, format!("0\t{}\n0\t{}\n", a.display(), b.display())).unwrap();
    let config = ConfigFile {
        path: root.join("config.toml"),
        home: Some(root.to_path_buf()),
    };
    config.add_notebook(&work).unwrap();
    app.update(|cx| {
        crate::init(cx);
        set_recent_file_for_test(recent, cx);
        set_config_file_for_test(config.clone(), cx);
        let config = super::notebooks::read_config_in(Some(config.clone()));
        super::registry::set_tabs(config.tabs, config.inbox, cx);
    });
    let (frame, cx) = app.add_window_view(Frame::dashboard);
    cx.simulate_resize(size(px(980.), px(760.)));
    cx.run_until_parked();
    (frame, config, cx)
}

fn press(cx: &mut VisualTestContext, name: &str, button: MouseButton) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let at = cx
        .update(|_, cx| Controls::get(cx, name))
        .unwrap_or_else(|| panic!("{name} is not drawn"));
    cx.simulate_mouse_down(at.center(), button, Modifiers::none());
    cx.simulate_mouse_up(at.center(), button, Modifiers::none());
    cx.run_until_parked();
}

fn row(list: &str, path: &Path) -> String {
    format!("{list}-row-{}", runtime::encode_path(path))
}

fn listed(config: &ConfigFile) -> Vec<(PathBuf, Option<String>)> {
    let tabs = config.load().unwrap().tabs;
    let notebooks = tabs
        .iter()
        .filter_map(|t| Some((t.root()?.to_path_buf(), t.look().name.clone())));
    notebooks.collect()
}

fn tab(root: &Path) -> String {
    format!("tab-{}", runtime::encode_path(root))
}

#[test]
fn a_recent_note_s_x_and_a_notebook_s_tab_menu_take_them_off_their_lists_and_leave_the_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let mut app = app();
    let (_, config, cx) = dashboard(&mut app, &root);
    let a = under(&root, "work/a.org");
    press(
        cx,
        &format!("{}-remove", row("recent", &a)),
        MouseButton::Left,
    );
    let paths: Vec<PathBuf> = cx.update(|_, cx| recent(cx).0.into_iter().map(|n| n.path).collect());
    assert_eq!(paths, [under(&root, "work/b.org")]);
    let kept = load_recent(&root.join("recent")).unwrap().0;
    assert_eq!(kept.len(), 1, "and the list on disk");
    assert!(a.exists(), "the note itself stays");

    let work = root.join("work");
    press(cx, &tab(&work), MouseButton::Right);
    press(cx, "menu-Remove from notebooks", MouseButton::Left);
    assert!(listed(&config).is_empty());
    assert!(work.join("a.org").exists(), "its notes stay");
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(
        cx.update(|_, cx| Controls::get(cx, &tab(&work))).is_none(),
        "and its tab is gone"
    );
}
