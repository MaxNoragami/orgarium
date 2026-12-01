//! Driving the date picker: open it on a date pill, click its named controls, read the text back.
use gpui::{Entity, Modifiers, Point, VisualTestContext, px};
use note_page::TextPage;

pub fn org(view: &Entity<TextPage>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |v, _| v.text().to_owned())
}

pub fn picking(view: &Entity<TextPage>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |v, _| v.is_picking())
}

pub fn center(cx: &mut VisualTestContext, name: &'static str) -> Point<gpui::Pixels> {
    bounds(cx, name)
        .unwrap_or_else(|| panic!("{name} is not on screen"))
        .center()
}

/// Where the control named `name` was drawn in the last frame.
pub fn bounds(cx: &mut VisualTestContext, name: &str) -> Option<gpui::Bounds<gpui::Pixels>> {
    cx.run_until_parked();
    cx.update(|_, cx| ui_kit::Controls::get(cx, name))
}

/// Click the control named `name`, after checking the controls rule on what is drawn.
pub fn click(cx: &mut VisualTestContext, name: &'static str) {
    let problems = super::control_problems(cx);
    assert!(problems.is_empty(), "before {name}: {problems:#?}");
    let p = center(cx, name);
    cx.simulate_click(p, Modifiers::none());
    cx.run_until_parked();
}

/// Where a press opens the pill of the first date in `org`: a little into it.
pub fn pill(view: &Entity<TextPage>, cx: &mut VisualTestContext, org: &str) -> Point<gpui::Pixels> {
    let at = org.find('<').unwrap();
    let p = view.read_with(cx, |v, _| v.point_of(at)).unwrap();
    gpui::point(p.x + px(8.), p.y)
}

/// Open the picker on the first date in `org`.
pub fn open_on<'a>(
    cx: &'a mut gpui::TestAppContext,
    org: &str,
) -> (Entity<TextPage>, &'a mut VisualTestContext) {
    let (view, cx) = super::open(cx, org);
    let p = pill(&view, cx, org);
    cx.simulate_click(p, Modifiers::none());
    cx.run_until_parked();
    assert!(picking(&view, cx), "the picker opens on {org:?}");
    (view, cx)
}

/// The pointer's shape the control named `name` set in the last frame.
pub fn cursor_on(cx: &mut VisualTestContext, name: &str) -> Option<gpui::CursorStyle> {
    cx.run_until_parked();
    cx.update(|_, cx| {
        let c = cx.try_global::<ui_kit::Controls>()?;
        c.cursors.get(name).copied()
    })
}
