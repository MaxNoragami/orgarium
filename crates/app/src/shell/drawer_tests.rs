//! The spine and the drawer: a notebook's tree over the page or beside the note, opened by its tab or its key.
use super::Shell;
use super::frame::{Frame, Shown};
use super::notebook_page_tests::{dashboard, drawn, notebook};
use super::tests::{app, folder, frame, open, real, step_key};
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use std::path::{Path, PathBuf};
use ui_kit::Controls;

/// `plan.org` of the work notebook, open in an active window 980 px wide.
fn plan<'a>(
    app: &'a mut TestAppContext,
    root: &Path,
) -> (Entity<Shell>, PathBuf, &'a mut VisualTestContext) {
    let work = notebook(root);
    let personal = root.join("personal");
    std::fs::create_dir_all(&personal).unwrap();
    std::fs::write(personal.join("ideas.org"), "#+title: Ideas\n").unwrap();
    app.update(|cx| {
        crate::init(cx);
        let listed = vec![folder(work.clone()), folder(personal)];
        super::registry::set_listed(listed, cx);
    });
    let (shell, cx) = open(app, work.join("meetings/plan.org"));
    cx.simulate_resize(size(px(980.), px(760.)));
    // Focus leaves the drawer only in the window that has the keys, as on a desktop; and the drawer comes at once,
    // as the test's clock does not run its slide.
    cx.update(|window, cx| {
        window.activate_window();
        cx.set_reduce_motion(true);
    });
    cx.run_until_parked();
    (shell, work, cx)
}

fn root_of(work: &Path) -> PathBuf {
    work.parent().unwrap().to_path_buf()
}

fn key() -> &'static str {
    if cfg!(target_os = "macos") {
        "cmd-\\"
    } else {
        "ctrl-\\"
    }
}

fn row(path: &Path) -> String {
    format!("drawer-row-{}", runtime::encode_path(path))
}

fn tab(root: &Path) -> String {
    format!("tab-{}", runtime::encode_path(root))
}

fn shown(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> PathBuf {
    shell.read_with(cx, |s, _| s.path.as_path().to_path_buf())
}

/// Whether the drawer shows, and docked beside the page rather than over it.
fn drawer(cx: &mut VisualTestContext) -> (bool, bool) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let frame = frame(cx);
    cx.update(|window, cx| {
        let f = frame.read(cx);
        (f.drawer_shown(window), f.docks(window))
    })
}

fn selected(cx: &mut VisualTestContext) -> Option<String> {
    drawer(cx);
    let frame = frame(cx);
    cx.update(|_, cx| {
        let tree = frame.read(cx).drawer.tree()?;
        let list = tree.read(cx).list.clone();
        list.read(cx).selected(cx).map(|s| s.to_string())
    })
}

fn drawer_has_keys(cx: &mut VisualTestContext) -> bool {
    let frame = frame(cx);
    cx.update(|window, cx| frame.read(cx).drawer.focus.contains_focused(window, cx))
}

fn click(cx: &mut VisualTestContext, name: &str) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let at = cx.update(|_, cx| Controls::get(cx, name)).unwrap();
    cx.simulate_click(at.center(), Modifiers::none());
    cx.run_until_parked();
}

/// The page the window shows: a notebook's, by its folder's name.
fn page_of(cx: &mut VisualTestContext) -> Option<String> {
    frame(cx).read_with(cx, |f: &Frame, cx| match &f.shown {
        Shown::Notebook(p) => Some(p.read(cx).root.file_name()?.to_string_lossy().into_owned()),
        _ => None,
    })
}

/// The notebook the drawer shows, by its folder's name.
fn showing(cx: &mut VisualTestContext) -> Option<String> {
    drawer(cx);
    let frame = frame(cx);
    cx.update(|_, cx| {
        let root = frame.read(cx).drawer.root()?;
        Some(root.file_name()?.to_string_lossy().into_owned())
    })
}

/// The pointer moved to `(x, y)` and left there a while.
fn rest(cx: &mut VisualTestContext, x: f32, y: f32) {
    cx.simulate_mouse_move(gpui::point(px(x), px(y)), None, Modifiers::none());
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(500));
    cx.run_until_parked();
    drawer(cx);
}

/// The pointer on the spine, below its tabs.
fn on_spine(cx: &mut VisualTestContext) {
    rest(cx, 20., 600.);
}

/// The pointer away from the spine and the drawer, over the page.
fn away(cx: &mut VisualTestContext) {
    rest(cx, 900., 600.);
}

fn hover(cx: &mut VisualTestContext, root: &Path, over: bool) {
    let (frame, root) = (frame(cx), root.to_path_buf());
    cx.update(|_, cx| frame.update(cx, |f, cx| f.hover_tab(root, over, cx)));
    cx.run_until_parked();
}

#[test]
fn the_pointer_on_the_spine_opens_the_note_s_notebook_over_the_page_until_it_moves_away() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (_, work, cx) = plan(&mut app, &real(&dir));
    assert_eq!(drawer(cx), (false, false), "it starts closed");
    assert!(drawn(cx, &tab(&work)), "and the notebook has its tab");
    on_spine(cx);
    assert_eq!(drawer(cx), (true, false), "over the page");
    assert_eq!(showing(cx).as_deref(), Some("work"));
    assert!(drawn(cx, "drawer-row-folder:hiring"));
    assert!(!drawn(cx, "drawer-column-0"), "titles only");
    assert!(!drawer_has_keys(cx), "the note keeps the keys");
    rest(cx, 150., 600.);
    assert_eq!(drawer(cx), (true, false), "on the drawer, it stays");
    away(cx);
    assert_eq!(drawer(cx), (false, false), "away, it goes");
}

#[test]
fn a_note_clicked_in_the_drawer_opens_here_and_the_drawer_stays_until_the_pointer_leaves() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (shell, work, cx) = plan(&mut app, &real(&dir));
    on_spine(cx);
    let release = work.join("release.org");
    click(cx, &row(&release));
    assert_eq!(shown(&shell, cx), release);
    assert_eq!(drawer(cx), (true, false), "the pointer is still on it");
    assert_eq!(selected(cx), Some(runtime::encode_path(&release)));
    away(cx);
    assert_eq!(drawer(cx), (false, false));
    cx.simulate_keystrokes(step_key(super::history::Step::Back));
    cx.run_until_parked();
    assert_eq!(shown(&shell, cx), work.join("meetings/plan.org"));
}

#[test]
fn a_click_on_another_tab_moves_the_drawer_and_on_its_own_tab_opens_the_page() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (_, work, cx) = plan(&mut app, &real(&dir));
    let personal = root_of(&work).join("personal");
    click(cx, &tab(&personal));
    assert_eq!(drawer(cx), (true, false), "a click opens it too");
    assert_eq!(showing(cx).as_deref(), Some("personal"));
    click(cx, &tab(&work));
    assert_eq!(showing(cx).as_deref(), Some("work"));
    click(cx, &tab(&personal));
    click(cx, &tab(&personal));
    assert_eq!(
        page_of(cx).as_deref(),
        Some("personal"),
        "its tab again: the page"
    );
    assert_eq!(drawer(cx), (false, false));
    cx.simulate_keystrokes(step_key(super::history::Step::Back));
    cx.run_until_parked();
    assert_eq!(page_of(cx), None, "and Back returns to the note");
}

#[test]
fn moved_to_another_notebook_the_drawer_goes_back_to_the_note_s_once_the_pointer_leaves() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (_, work, cx) = plan(&mut app, &real(&dir));
    let personal = root_of(&work).join("personal");
    on_spine(cx);
    click(cx, &tab(&personal));
    assert_eq!(showing(cx).as_deref(), Some("personal"));
    away(cx);
    on_spine(cx);
    assert_eq!(showing(cx).as_deref(), Some("work"));
}

#[test]
fn the_sidebar_button_pins_the_drawer_beside_the_note_until_it_is_pressed_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (shell, work, cx) = plan(&mut app, &real(&dir));
    let ui = root_of(&work).join("ui");
    cx.update(|_, cx| super::ui_state::load_for_test(ui.clone(), cx));
    click(cx, "sidebar");
    assert_eq!(drawer(cx), (true, true), "docked");
    let kept = std::fs::read_to_string(&ui).unwrap_or_default();
    assert!(
        kept.contains("drawer = pinned"),
        "and kept for the next launch: {kept}"
    );
    click(cx, &row(&work.join("release.org")));
    assert_eq!(shown(&shell, cx), work.join("release.org"));
    away(cx);
    assert_eq!(drawer(cx), (true, true), "it stays");
    cx.simulate_resize(size(px(600.), px(760.)));
    assert_eq!(drawer(cx), (false, false), "a narrow window docks none");
    cx.simulate_resize(size(px(980.), px(760.)));
    assert_eq!(drawer(cx), (true, true));
    cx.simulate_keystrokes(key());
    assert_eq!(drawer(cx), (false, false), "the key unpins it");
    cx.simulate_keystrokes(key());
    assert_eq!(drawer(cx), (true, true), "and pins it again");
}

#[test]
fn a_tab_opens_its_notebook_on_the_dashboard_and_a_note_opens_in_the_window() {
    let dir = tempfile::tempdir().unwrap();
    let work = notebook(&real(&dir));
    let mut app = app();
    let (frame, cx) = dashboard(&mut app, &work);
    cx.update(|window, cx| {
        window.activate_window();
        cx.set_reduce_motion(true);
    });
    click(cx, &tab(&work));
    assert_eq!(drawer(cx), (true, false));
    click(cx, &row(&work.join("release.org")));
    let path = frame.read_with(cx, |f: &Frame, cx| {
        f.shell().map(|s| s.read(cx).path.as_path().to_path_buf())
    });
    assert_eq!(path, Some(work.join("release.org")));
}

#[test]
fn the_drawer_s_page_button_opens_the_notebook_s_page() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (_, work, cx) = plan(&mut app, &real(&dir));
    on_spine(cx);
    click(cx, "drawer-notebook");
    let page = frame(cx).read_with(cx, |f: &Frame, cx| match &f.shown {
        Shown::Notebook(p) => Some((p.read(cx).root.clone(), p.read(cx).tree.read(cx).tree())),
        _ => None,
    });
    assert_eq!(page, Some((work, true)));
    assert_eq!(drawer(cx), (false, false));
}

#[test]
fn the_docked_divider_dragged_far_left_unpins_the_drawer_and_far_right_opens_the_page() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (_, _, cx) = plan(&mut app, &real(&dir));
    cx.simulate_keystrokes(key());
    assert_eq!(drawer(cx), (true, true));
    let frame = frame(cx);
    let let_go = |w: f32, cx: &mut VisualTestContext| {
        cx.update(|window, cx| frame.update(cx, |f, cx| f.docked_resized(w, window, cx)));
        cx.run_until_parked();
    };
    let_go(150., cx);
    assert_eq!(drawer(cx), (false, false), "unpinned, gone");
    assert!(!frame.read_with(cx, |f, _| f.drawer.pinned));
    cx.simulate_keystrokes(key());
    let_go(300., cx);
    assert_eq!(drawer(cx), (true, true), "an ordinary width stays");
    let_go(700., cx);
    assert_eq!(page_of(cx).as_deref(), Some("work"));
}

#[test]
fn the_floating_edge_dragged_past_the_page_s_room_says_so_and_on_letting_go_opens_the_page() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (_, _, cx) = plan(&mut app, &real(&dir));
    on_spine(cx);
    let frame = frame(cx);
    let left = frame.read_with(cx, |f, _| f.drawer.area.get().unwrap().left());
    let drag = |x: f32, cx: &mut VisualTestContext| {
        cx.update(|window, cx| frame.update(cx, |f, cx| f.drag_float(left + px(x), window, cx)));
    };
    drag(400., cx);
    assert!(!frame.read_with(cx, |f, _| f.drawer.beyond));
    cx.update(|window, cx| frame.update(cx, |f, cx| f.let_float(window, cx)));
    assert!(drawn(cx, "drawer-column-0"), "wider, it shows the time");
    drag(700., cx);
    assert!(
        frame.read_with(cx, |f, _| f.drawer.beyond),
        "past the page's room"
    );
    cx.update(|window, cx| frame.update(cx, |f, cx| f.let_float(window, cx)));
    cx.run_until_parked();
    assert_eq!(page_of(cx).as_deref(), Some("work"));
    assert_eq!(
        frame.read_with(cx, |f, _| f.drawer.float_width),
        400.,
        "the drawer keeps the width it had before"
    );
}

#[test]
fn a_tab_under_the_pointer_stands_out_and_the_page_s_tab_stays_out() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (_, work, cx) = plan(&mut app, &real(&dir));
    let personal = root_of(&work).join("personal");
    let width = |cx: &mut VisualTestContext, root: &Path| {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let name = tab(root);
        cx.update(|_, cx| Controls::get(cx, &name))
            .unwrap()
            .size
            .width
    };
    let at_rest = width(cx, &personal);
    let page = width(cx, &work);
    assert!(page > at_rest, "the tab of the page shown stands out");
    hover(cx, &personal, true);
    assert!(
        width(cx, &personal) > at_rest,
        "the one under the pointer comes out"
    );
    assert_eq!(width(cx, &work), page, "and the page's stays");
}

#[test]
fn a_note_gone_from_its_folder_is_not_opened_and_the_drawer_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (shell, work, cx) = plan(&mut app, &real(&dir));
    cx.simulate_keystrokes(key());
    let release = work.join("release.org");
    let name = row(&release);
    assert!(drawn(cx, &name));
    std::fs::remove_file(&release).unwrap();
    click(cx, &name);
    assert_eq!(shown(&shell, cx), work.join("meetings/plan.org"));
    let tree = frame(cx).read_with(cx, |f: &Frame, _| f.drawer.tree().unwrap());
    let error = tree.read_with(cx, |t, _| t.error.clone());
    assert_eq!(
        error.as_deref(),
        Some("\u{201c}release\u{201d} was moved or deleted.")
    );
    assert!(!drawn(cx, &name), "and its row is gone");
}

#[test]
fn a_click_on_no_row_selects_none() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (_, _, cx) = plan(&mut app, &real(&dir));
    cx.simulate_keystrokes(key());
    let body = cx.update(|_, cx| Controls::get(cx, "drawer-body"));
    let body = body.expect("the list's body is drawn");
    let release = root_of_plan(cx);
    click(cx, &row(&release));
    assert!(selected(cx).is_some());
    let below = gpui::point(body.center().x, body.bottom() - px(20.));
    cx.simulate_click(below, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(selected(cx), None);
}

/// The release note of the notebook the drawer shows.
fn root_of_plan(cx: &mut VisualTestContext) -> PathBuf {
    let frame = frame(cx);
    cx.update(|_, cx| frame.read(cx).drawer.root().unwrap().join("release.org"))
}

#[test]
fn a_note_opened_by_a_name_with_no_file_gets_its_file_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let work = notebook(&root);
    let app = app();
    app.update(|cx| {
        crate::init(cx);
        super::registry::set_listed(vec![folder(work.clone())], cx);
    });
    let fresh = work.join("drafts/fresh.org");
    let canon = runtime::CanonicalPath::resolve(&fresh).unwrap();
    let opened = app.update(|cx| super::load_note(canon, false, cx));
    app.run_until_parked();
    drop(opened);
    assert!(fresh.is_file(), "made, with its folder");
    assert_eq!(std::fs::read_to_string(&fresh).unwrap(), "");
}

#[test]
fn home_puts_the_drawer_away() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (_, _, cx) = plan(&mut app, &real(&dir));
    on_spine(cx);
    assert_eq!(drawer(cx), (true, false));
    click(cx, "tab-home");
    assert_eq!(drawer(cx), (false, false));
}

#[test]
fn a_row_s_menu_keeps_the_drawer_while_the_pointer_is_on_it_and_the_drawer_goes_once_it_closes() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (_, work, cx) = plan(&mut app, &real(&dir));
    on_spine(cx);
    let release = runtime::encode_path(&work.join("release.org"));
    rest(cx, 150., 233.);
    click(cx, &format!("drawer-row-{release}-menu"));
    let tree = frame(cx).read_with(cx, |f: &Frame, _| f.drawer.tree().unwrap());
    assert!(
        tree.read_with(cx, |t, _| t.menu.is_some()),
        "the menu is open"
    );
    away(cx);
    assert_eq!(drawer(cx), (true, false), "the menu keeps it");
    cx.simulate_click(gpui::point(px(900.), px(600.)), Modifiers::none());
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(500));
    cx.run_until_parked();
    assert!(
        tree.read_with(cx, |t, _| t.menu.is_none()),
        "a press outside closes the menu"
    );
    assert_eq!(
        drawer(cx),
        (false, false),
        "and once it closes, the drawer goes"
    );
}
