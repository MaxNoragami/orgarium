use super::drawer_pin_tests::{drag_to, let_go};
use super::drawer_tests::{
    away, click, drawer, key, on_spine, page_of, plan, rest, root_of, row, showing, tab,
};
use super::tests::{app, frame, real};
use gpui::VisualTestContext;
use runtime::spine::Key;
use std::path::Path;
use ui_kit::Controls;

pub(super) fn rest_on_tab(cx: &mut VisualTestContext, root: &Path) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let at = cx.update(|_, cx| Controls::get(cx, &tab(root))).unwrap();
    rest(cx, f32::from(at.center().x), f32::from(at.center().y));
}

fn shows(cx: &mut VisualTestContext) -> Option<String> {
    drawer(cx).0.then(|| showing(cx)).flatten()
}

fn chosen(cx: &mut VisualTestContext) -> String {
    drawer(cx);
    let frame = frame(cx);
    cx.update(|_, cx| match &frame.read(cx).drawer.chosen {
        Key::Home => "Home".to_owned(),
        key => key
            .root()
            .unwrap()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned(),
    })
}

fn tree_is_chosen(cx: &mut VisualTestContext) -> bool {
    let frame = frame(cx);
    cx.update(|_, cx| {
        let drawer = &frame.read(cx).drawer;
        drawer
            .tree()
            .is_some_and(|t| t.read(cx).tab == drawer.chosen)
    })
}

type Step = fn(&mut VisualTestContext, &Path);

struct Case {
    case: &'static str,
    setup: Step,
    act: Step,
    drawer: (bool, bool),
    shows: Option<&'static str>,
    chosen: &'static str,
    page: Option<&'static str>,
}

fn case(
    case: &'static str,
    setup: Step,
    act: Step,
    drawer: (bool, bool),
    shows: Option<&'static str>,
    chosen: &'static str,
    page: Option<&'static str>,
) -> Case {
    Case {
        case,
        setup,
        act,
        drawer,
        shows,
        chosen,
        page,
    }
}

const FLOATING: (bool, bool) = (true, false);
const DOCKED: (bool, bool) = (true, true);
const CLOSED: (bool, bool) = (false, false);

fn none(_: &mut VisualTestContext, _: &Path) {}

fn rested(cx: &mut VisualTestContext, personal: &Path) {
    rest_on_tab(cx, personal);
}

fn by_the_pointer() -> Vec<Case> {
    let personal = Some("personal");
    vec![
        case("a rest", none, rested, FLOATING, personal, "work", None),
        case(
            "back from the drawer's list",
            |cx, work| {
                rest_on_tab(cx, work);
                let frame = frame(cx);
                let card = cx.update(|_, cx| frame.read(cx).drawer.area.get()).unwrap();
                rest(cx, f32::from(card.center().x), f32::from(card.center().y));
            },
            rested,
            FLOATING,
            personal,
            "work",
            None,
        ),
        case(
            "it moves with the pointer",
            none,
            |cx, personal| {
                rest_on_tab(cx, personal);
                rest_on_tab(cx, &personal.parent().unwrap().join("work"));
            },
            FLOATING,
            Some("work"),
            "work",
            None,
        ),
        case(
            "a rest then a leave",
            none,
            |cx, personal| {
                rest_on_tab(cx, personal);
                away(cx);
            },
            CLOSED,
            None,
            "work",
            None,
        ),
        case(
            "back on the spine, the lit tab",
            none,
            |cx, personal| {
                rest_on_tab(cx, personal);
                away(cx);
                on_spine(cx);
            },
            FLOATING,
            Some("work"),
            "work",
            None,
        ),
    ]
}

fn by_a_click() -> Vec<Case> {
    let personal = Some("personal");
    vec![
        case(
            "a rest then a click",
            none,
            |cx, personal| {
                rest_on_tab(cx, personal);
                click(cx, &tab(personal));
            },
            CLOSED,
            None,
            "personal",
            personal,
        ),
        case(
            "a click without a rest",
            none,
            |cx, personal| click(cx, &tab(personal)),
            FLOATING,
            personal,
            "personal",
            None,
        ),
        case(
            "a note opened from the preview",
            none,
            |cx, personal| {
                rest_on_tab(cx, personal);
                click(cx, &row(&personal.join("ideas.org")));
            },
            FLOATING,
            personal,
            "personal",
            None,
        ),
        case(
            "the sidebar button during a preview",
            none,
            |cx, personal| {
                rest_on_tab(cx, personal);
                click(cx, "sidebar");
            },
            DOCKED,
            Some("work"),
            "work",
            None,
        ),
        case(
            "open as a page during a preview",
            none,
            |cx, personal| {
                rest_on_tab(cx, personal);
                click(cx, "drawer-notebook");
            },
            CLOSED,
            None,
            "personal",
            personal,
        ),
        case(
            "the edge dragged to the page during a preview",
            none,
            |cx, personal| {
                rest_on_tab(cx, personal);
                drag_to(cx, 700.);
                let_go(cx);
            },
            CLOSED,
            None,
            "personal",
            personal,
        ),
    ]
}

fn pinned_beside_home(cx: &mut VisualTestContext, work: &Path) {
    cx.simulate_keystrokes(key());
    let loose = root_of(work).join("loose.org");
    std::fs::write(&loose, "#+title: Loose\n").unwrap();
    let frame = frame(cx);
    cx.update(|window, cx| {
        frame.update(cx, |f, cx| f.open_here_from(loose, Key::Home, window, cx))
    });
    cx.run_until_parked();
}

fn where_none_shows() -> Vec<Case> {
    vec![
        case(
            "docked",
            |cx, _| cx.simulate_keystrokes(key()),
            rested,
            DOCKED,
            Some("work"),
            "work",
            None,
        ),
        case(
            "on a page",
            |cx, work| {
                click(cx, &tab(work));
                click(cx, &tab(work));
            },
            rested,
            CLOSED,
            None,
            "work",
            Some("work"),
        ),
        case(
            "pinned beside a note under Home",
            pinned_beside_home,
            rested,
            FLOATING,
            Some("personal"),
            "Home",
            None,
        ),
        case(
            "pinned beside a note under Home, then a leave",
            pinned_beside_home,
            |cx, personal| {
                rest_on_tab(cx, personal);
                away(cx);
            },
            CLOSED,
            None,
            "Home",
            None,
        ),
    ]
}

#[test]
fn resting_on_a_tab_previews_its_notebook_in_the_floating_drawer_and_a_click_on_it_opens_its_page()
{
    let all = [by_the_pointer(), by_a_click(), where_none_shows()];
    for c in all.into_iter().flatten() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app();
        let (_, work, cx) = plan(&mut app, &real(&dir));
        (c.setup)(cx, &work);
        (c.act)(cx, &root_of(&work).join("personal"));
        let case = c.case;
        assert_eq!(drawer(cx), c.drawer, "{case}: the drawer");
        assert_eq!(shows(cx).as_deref(), c.shows, "{case}: it shows");
        assert_eq!(chosen(cx), c.chosen, "{case}: the chosen tab");
        assert_eq!(page_of(cx).as_deref(), c.page, "{case}: the page");
        if c.drawer == DOCKED {
            assert!(tree_is_chosen(cx), "{case}: docked, the chosen tab's tree");
        }
    }
}
