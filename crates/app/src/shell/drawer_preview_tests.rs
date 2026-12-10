use super::drawer_tests::{
    away, click, drawer, key, on_spine, page_of, plan, rest, root_of, showing, tab,
};
use super::tests::{app, frame, real};
use gpui::VisualTestContext;
use std::path::Path;
use ui_kit::Controls;

fn rest_on_tab(cx: &mut VisualTestContext, root: &Path) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let at = cx.update(|_, cx| Controls::get(cx, &tab(root))).unwrap();
    rest(cx, f32::from(at.center().x), f32::from(at.center().y));
}

#[test]
fn resting_on_a_tab_shows_its_notebook_in_the_floating_drawer_and_a_click_then_opens_its_page() {
    type Case = (
        &'static str,
        fn(&mut VisualTestContext, &Path),
        (bool, bool),
        Option<&'static str>,
    );
    let cases: [Case; 4] = [
        ("floating", |_, _| {}, (true, false), Some("personal")),
        (
            "back from the drawer's list",
            |cx, work| {
                rest_on_tab(cx, work);
                let frame = frame(cx);
                let card = cx.update(|_, cx| frame.read(cx).drawer.area.get()).unwrap();
                rest(cx, f32::from(card.center().x), f32::from(card.center().y));
            },
            (true, false),
            Some("personal"),
        ),
        (
            "docked",
            |cx, _| cx.simulate_keystrokes(key()),
            (true, true),
            Some("work"),
        ),
        (
            "on a page",
            |cx, work| {
                click(cx, &tab(work));
                click(cx, &tab(work));
            },
            (false, false),
            None,
        ),
    ];
    for (case, setup, want, shows) in cases {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app();
        let (_, work, cx) = plan(&mut app, &real(&dir));
        setup(cx, &work);
        rest_on_tab(cx, &root_of(&work).join("personal"));
        assert_eq!(drawer(cx), want, "{case}");
        if shows.is_some() {
            assert_eq!(showing(cx).as_deref(), shows, "{case}");
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (_, work, cx) = plan(&mut app, &real(&dir));
    let personal = root_of(&work).join("personal");
    rest_on_tab(cx, &personal);
    rest_on_tab(cx, &work);
    assert_eq!(
        showing(cx).as_deref(),
        Some("work"),
        "it moves with the pointer"
    );
    rest_on_tab(cx, &personal);
    away(cx);
    assert_eq!(drawer(cx), (false, false));
    on_spine(cx);
    assert_eq!(showing(cx).as_deref(), Some("work"), "back to the lit tab");
    rest_on_tab(cx, &personal);
    click(cx, &tab(&personal));
    assert_eq!(
        page_of(cx).as_deref(),
        Some("personal"),
        "a click after a rest opens the page"
    );
}
