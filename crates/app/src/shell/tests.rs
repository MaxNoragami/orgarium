use super::Shell;
use gpui::{Entity, TestAppContext, TestDispatcher, VisualTestContext, px, size};
use std::{fs, path::PathBuf, time::Duration};

fn app() -> TestAppContext {
    let text = gpui_platform::current_platform(true).text_system();
    TestAppContext::build_with_text_system(TestDispatcher::new(7), None, text)
}

fn open(app: &mut TestAppContext, path: PathBuf) -> (Entity<Shell>, &mut VisualTestContext) {
    app.update(crate::init);
    let (shell, cx) = app.add_window_view(move |window, cx| Shell::open(path, window, cx).unwrap());
    cx.simulate_resize(size(px(900.), px(800.)));
    cx.run_until_parked();
    (shell, cx)
}

#[test]
fn saves_exact_source_and_autosaves_edits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("note.org");
    let source = "\n#+TiTlE: Sample  \n\nText with *bold* and λ";
    fs::write(&path, source).unwrap();
    let mut app = app();
    let clock = app.executor();
    let (_, cx) = open(&mut app, path.clone());
    cx.simulate_keystrokes("ctrl-s");
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    cx.simulate_keystrokes("ctrl-end");
    cx.simulate_input("!");
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    clock.advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(&path).unwrap(), format!("{source}!"));
    cx.simulate_input("?");
    cx.simulate_keystrokes("ctrl-s");
    assert_eq!(fs::read_to_string(&path).unwrap(), format!("{source}!?"));
}

#[test]
fn follows_a_saved_heading_id_and_restores_the_caret_on_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("note.org");
    let source = "Jump to [[id:new][there]].\n\n* Target\n:PROPERTIES:\n:ID: old\n:END:\n";
    fs::write(&path, source).unwrap();
    let mut app = app();
    let (shell, cx) = open(&mut app, path.clone());
    let page = shell.read_with(cx, |s, _| s.page.clone());
    page.update(cx, |p, cx| p.set_caret(source.find("old").unwrap(), cx));
    cx.simulate_keystrokes("shift-right shift-right shift-right");
    cx.simulate_input("new");
    let link_caret = source.find("there").unwrap() + 1;
    page.update(cx, |p, cx| p.set_caret(link_caret, cx));
    cx.simulate_keystrokes("ctrl-enter");
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        source.replace("old", "new")
    );
    let caret =
        |cx: &mut VisualTestContext| shell.read_with(cx, |s, cx| s.page.read(cx).editor.sel.head);
    assert_eq!(caret(cx), source.find("* Target").unwrap());
    cx.simulate_keystrokes("alt-left");
    assert_eq!(caret(cx), link_caret);
}
