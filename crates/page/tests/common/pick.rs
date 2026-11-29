//! Driving the date picker on the block page: open it on a date, click
//! its named controls, read the text back.

use gpui::{Entity, Modifiers, Point, VisualTestContext};
use note_page::PageView;

pub fn org(view: &Entity<PageView>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |v, _| v.editor.org())
}

pub fn picking(view: &Entity<PageView>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |v, _| v.is_picking_date())
}

pub fn center(cx: &mut VisualTestContext, name: &'static str) -> Point<gpui::Pixels> {
    bounds(cx, name)
        .unwrap_or_else(|| panic!("{name} is not on screen"))
        .center()
}

/// Where the control named `name` was drawn, as a playbook finds it.
pub fn bounds(cx: &mut VisualTestContext, name: &str) -> Option<gpui::Bounds<gpui::Pixels>> {
    cx.run_until_parked();
    cx.update(|_, cx| ui_kit::Controls::get(cx, name))
}

pub fn click(cx: &mut VisualTestContext, name: &'static str) {
    let p = center(cx, name);
    cx.simulate_click(p, Modifiers::none());
    cx.run_until_parked();
}

/// Open the picker on the first date in a one-line note.
pub fn open_on<'a>(
    cx: &'a mut gpui::TestAppContext,
    org: &str,
) -> (Entity<PageView>, &'a mut VisualTestContext) {
    let (view, cx) = super::open(cx, org);
    let at = org.find('<').unwrap() + 1;
    let p = view
        .read_with(cx, |v, _| v.point_of(org_edit::Pos::new(0, at)))
        .unwrap();
    cx.simulate_click(p, Modifiers::none());
    cx.run_until_parked();
    assert!(picking(&view, cx));
    (view, cx)
}
