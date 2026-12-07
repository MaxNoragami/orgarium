//! The spine's mark button and the dashboard banner.
use super::dashboard::BANNER;
use super::drawer_tests::{click, drawer, on_spine, plan, rest, shown};
use super::frame::{Frame, Shown};
use super::history::Step;
use super::notebook_page_tests::drawn;
use super::spine::MARK;
use super::tests::{app, frame, real, step_key};
use gpui::VisualTestContext;
use ui_kit::Controls;

fn on_dashboard(cx: &mut VisualTestContext) -> bool {
    frame(cx).read_with(cx, |f: &Frame, _| matches!(f.shown, Shown::Dashboard(_)))
}

#[test]
fn the_mark_shows_the_dashboard_with_its_banner_and_back_returns_to_the_note() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (shell, work, cx) = plan(&mut app, &real(&dir));
    assert!(!on_dashboard(cx));
    click(cx, MARK);
    assert!(on_dashboard(cx), "the mark shows the dashboard");
    assert!(drawn(cx, BANNER), "with the banner over its notes");
    cx.simulate_keystrokes(step_key(Step::Back));
    cx.run_until_parked();
    assert!(!on_dashboard(cx), "Back leaves the dashboard");
    assert_eq!(shown(&shell, cx), work.join("meetings/plan.org"));
}

/// The mark button's accessible label and disabled state.
fn mark(cx: &mut VisualTestContext) -> (String, bool) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|_, cx| {
        let labels = cx.default_global::<Controls>().buttons[MARK].clone();
        (labels.label.to_string(), labels.disabled)
    })
}

#[test]
fn the_mark_rests_while_the_dashboard_shows() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (shell, work, cx) = plan(&mut app, &real(&dir));
    assert_eq!(mark(cx), ("Dashboard".to_owned(), false));
    click(cx, MARK);
    assert_eq!(mark(cx), ("Dashboard".to_owned(), true), "on the dashboard");
    click(cx, MARK);
    assert!(on_dashboard(cx));
    // The second click added no history entry.
    cx.simulate_keystrokes(step_key(Step::Back));
    cx.run_until_parked();
    assert!(!on_dashboard(cx));
    assert_eq!(shown(&shell, cx), work.join("meetings/plan.org"));
    assert!(!mark(cx).1, "and works again from the note");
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
