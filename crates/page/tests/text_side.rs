//! The side of a position at a soft wrap holds wherever the page uses the caret: scrolling to it, a right click, and the bounds the input method asks for.
mod common;
use common::{app, open_text};
use gpui::{EntityInputHandler, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, px, size};

fn paragraph() -> String {
    format!("{}\n", ["wrapping words"; 60].join(" "))
}

/// Where each text row starts, for a note that is one paragraph.
fn starts(rows: &[String]) -> Vec<usize> {
    let mut at = 0;
    let mut out = Vec::new();
    for r in rows.iter().filter(|r| !r.is_empty()) {
        out.push(at);
        at += r.len();
    }
    out
}

#[test]
fn end_on_the_last_row_in_view_does_not_scroll_to_the_next() {
    let org = paragraph();
    let mut cx = app();
    let (view, cx) = open_text(&mut cx, &org);
    cx.simulate_resize(size(px(900.), px(300.)));
    cx.run_until_parked();
    let rows = view.read_with(cx, |v, _| v.rows());
    let k = rows
        .iter()
        .rposition(|(t, h)| *t + *h + px(48.) <= px(300.))
        .unwrap();
    let p = view.read_with(cx, |v, _| v.row_point(k, px(100.)).unwrap());
    cx.simulate_click(p, Modifiers::none());
    cx.simulate_keystrokes("home end");
    assert_eq!(view.read_with(cx, |v, _| v.caret_row()), Some(k));
    assert_eq!(
        view.read_with(cx, |v, _| v.scroll_top()),
        px(0.),
        "row {k} is in view"
    );
}

#[test]
fn a_right_click_right_of_a_wrapped_row_puts_the_caret_on_that_row() {
    let org = paragraph();
    let mut cx = app();
    let (view, cx) = open_text(&mut cx, &org);
    let s = starts(&view.read_with(cx, |v, _| v.row_texts()));
    let p = view.read_with(cx, |v, _| v.row_point(1, px(740.)).unwrap());
    cx.simulate_event(MouseDownEvent {
        position: p,
        modifiers: Modifiers::none(),
        button: MouseButton::Right,
        click_count: 1,
        first_mouse: false,
    });
    cx.simulate_event(MouseUpEvent {
        position: p,
        modifiers: Modifiers::none(),
        button: MouseButton::Right,
        click_count: 1,
    });
    cx.run_until_parked();
    let (row, head) = view.read_with(cx, |v, _| (v.caret_row(), v.editor.sel.head));
    assert_eq!(
        (row, head),
        (Some(1), s[2]),
        "the caret stays at the end of row 1"
    );
    assert!(
        view.read_with(cx, |v, _| v.context_commands()).is_some(),
        "the menu opened"
    );
}

#[test]
fn the_bounds_of_a_range_ending_at_a_wrap_cover_its_row() {
    let org = paragraph();
    let mut cx = app();
    let (view, cx) = open_text(&mut cx, &org);
    let s = starts(&view.read_with(cx, |v, _| v.row_texts()));
    let row = view.read_with(cx, |v, _| v.rows()[1]);
    let b = cx
        .update(|window, cx| {
            view.update(cx, |v, cx| {
                v.bounds_for_range(s[1]..s[2], Default::default(), window, cx)
            })
        })
        .unwrap();
    let left = view.read_with(cx, |v, _| v.row_point(1, px(0.)).unwrap());
    assert!((b.left() - left.x).abs() < px(1.), "{b:?} starts the row");
    assert!(b.size.width > px(500.), "{b:?} spans the row");
    let top = view.read_with(cx, |v, _| v.row_point(1, px(0.)).unwrap().y - row.1 / 2.);
    assert!(
        b.top() >= top - px(1.) && b.bottom() <= top + row.1 + px(1.),
        "{b:?} on row 1"
    );
}
