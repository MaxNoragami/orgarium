//! The spine's mark, which opens the About card, and the dashboard banner.
use super::about::{ABOUT, CLOSE, PICK, TEXT, TOGGLE, build_line, version_line};
use super::dashboard::BANNER;
use super::drawer_tests::{click, drawer, on_spine, plan, rest, shown};
use super::frame::Frame;
use super::notebook_page_tests::drawn;
use super::spine::MARK;
use super::tests::{app, frame, real};
use gpui::{Focusable, VisualTestContext};

/// The license the open About card shows, or `None` for its summary; `Err` when the card is closed.
fn about(cx: &mut VisualTestContext) -> Result<Option<usize>, ()> {
    frame(cx).read_with(cx, |f: &Frame, cx| {
        let (card, _) = f.about.as_ref().ok_or(())?;
        Ok(card.read(cx).license)
    })
}

#[test]
fn the_mark_opens_about_over_the_note_and_close_closes_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (shell, work, cx) = plan(&mut app, &real(&dir));
    click(cx, MARK);
    assert_eq!(about(cx), Ok(None), "the card opens on its summary");
    assert!(drawn(cx, ABOUT));
    click(cx, CLOSE);
    assert_eq!(about(cx), Err(()));
    assert!(!drawn(cx, ABOUT));
    assert_eq!(
        shown(&shell, cx),
        work.join("meetings/plan.org"),
        "the note stays"
    );
}

#[test]
fn escape_closes_about_and_gives_the_keys_back_to_the_note() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (shell, _work, cx) = plan(&mut app, &real(&dir));
    click(cx, MARK);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(about(cx), Err(()));
    let page = shell.read_with(cx, |s, cx| s.page.focus_handle(cx));
    assert!(cx.update(|window, _| page.is_focused(window)));
}

#[test]
fn licenses_shows_each_bundled_text_and_back_returns_to_the_summary() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (_shell, _work, cx) = plan(&mut app, &real(&dir));
    click(cx, MARK);
    click(cx, TOGGLE);
    assert_eq!(about(cx), Ok(Some(0)), "the app's own license first");
    assert!(drawn(cx, TEXT));
    click(cx, PICK);
    click(cx, &format!("{PICK}-2"));
    assert_eq!(about(cx), Ok(Some(2)));
    click(cx, TOGGLE);
    assert_eq!(about(cx), Ok(None));
}

#[test]
fn the_version_line_names_the_crate_version() {
    assert_eq!(
        version_line(),
        format!("Version {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn the_build_line_gives_the_utc_date_and_the_commit_when_known() {
    // 2026-12-07 23:59:59 UTC.
    let at = 1_796_687_999;
    assert_eq!(
        build_line(at, "54441e6"),
        "Built on 7 December 2026 · 54441e6"
    );
    assert_eq!(build_line(at, ""), "Built on 7 December 2026");
}

#[test]
fn the_dashboard_shows_the_banner() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (_shell, _work, cx) = plan(&mut app, &real(&dir));
    assert!(!drawn(cx, BANNER));
    let frame = frame(cx);
    cx.update(|window, cx| frame.update(cx, |f, cx| f.go_home(window, cx)));
    cx.run_until_parked();
    assert!(drawn(cx, BANNER));
}

#[test]
fn the_pointer_on_the_mark_leaves_the_drawer_closed_and_on_the_tabs_opens_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (_shell, _work, cx) = plan(&mut app, &real(&dir));
    rest(cx, 20., 20.);
    assert_eq!(drawer(cx), (false, false), "the mark's strip opens nothing");
    on_spine(cx);
    assert!(drawer(cx).0, "the tabs' part still opens the drawer");
}
