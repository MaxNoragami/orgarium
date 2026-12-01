//! A property drawer as a pill until the caret enters it, and the drawers that stay Org text.
mod common;
use common::{app, block_heights, caret_line, open, put_caret};
use gpui::VisualTestContext;

const DRAWER: &str = "* Head\n:PROPERTIES:\n:ID: 1\n:CREATED: today\n:END:\nBody\n";

#[test]
fn a_property_drawer_is_a_chip_until_the_caret_enters() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, DRAWER);
    let drawer = DRAWER.find(":PROPERTIES:").unwrap();
    put_caret(&view, cx, DRAWER.len());
    assert_eq!(
        view.read_with(cx, |v, _| v.shown_at(drawer)),
        " 2 properties "
    );
    let closed = block_heights(&view, cx)[1];
    put_caret(&view, cx, 0);
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    let head = view.read_with(cx, |v, _| v.editor.sel.head);
    assert!(head >= drawer, "Down from the heading enters the drawer");
    let open_text = &DRAWER[drawer..DRAWER.find("\nBody").unwrap()];
    assert_eq!(view.read_with(cx, |v, _| v.shown_at(drawer)), open_text);
    assert!(
        block_heights(&view, cx)[1] >= closed * 4.,
        "a row for each line"
    );
    assert_eq!(view.read_with(cx, |v, _| v.text().to_owned()), DRAWER);
}

#[test]
fn other_drawers_stay_org_text() {
    let org = "* Head\n:LOGBOOK:\n- note\n:END:\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    put_caret(&view, cx, 0);
    let at = org.find(":LOGBOOK:").unwrap();
    assert_eq!(
        view.read_with(cx, |v, _| v.shown_at(at)),
        ":LOGBOOK:\n- note\n:END:"
    );
}

#[test]
fn up_into_a_closed_drawer_lands_on_its_last_line_and_down_on_its_first() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, DRAWER);
    put_caret(&view, cx, DRAWER.find("Body").unwrap());
    for line in [4, 3, 2, 1, 0] {
        cx.simulate_keystrokes("up");
        cx.run_until_parked();
        assert_eq!(caret_line(&view, cx, DRAWER), line, "Up");
    }
    put_caret(&view, cx, DRAWER.len());
    put_caret(&view, cx, 0);
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert_eq!(caret_line(&view, cx, DRAWER), 1, "Down");
}

#[test]
fn a_drawer_pill_is_set_as_planning_pills_are() {
    let org = "* Head\nSCHEDULED: <2026-11-28 Sat>\n:PROPERTIES:\n:ID: 1\n:END:\n\nBody\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    put_caret(&view, cx, org.len());
    let face = |cx: &mut VisualTestContext, at| view.read_with(cx, |v, _| v.face_at(at));
    let planning = face(cx, org.find("SCHEDULED").unwrap());
    let drawer = face(cx, org.find(":PROPERTIES:").unwrap());
    assert!(planning.is_some());
    assert_eq!(drawer, planning);
}
