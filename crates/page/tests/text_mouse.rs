//! The mouse on the text page: click counts and their units, dragging
//! and Shift by the unit first selected, clicks off the text landing on
//! the nearest row, scrolling while a drag holds an edge, the edit menu.
mod common;
use common::{app, open};
use gpui::{
    Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, VisualTestContext, point,
    px,
};
use note_page::TextPage;
use std::time::Duration;

fn press(cx: &mut VisualTestContext, p: Point<Pixels>, n: usize, modifiers: Modifiers) {
    cx.simulate_event(MouseDownEvent {
        position: p,
        modifiers,
        button: MouseButton::Left,
        click_count: n,
        first_mouse: false,
    });
}

fn release(cx: &mut VisualTestContext, p: Point<Pixels>, n: usize) {
    cx.simulate_event(MouseUpEvent {
        position: p,
        modifiers: Modifiers::none(),
        button: MouseButton::Left,
        click_count: n,
    });
}

/// `n` presses in a row at `p`, as a double or triple click is.
fn clicks(cx: &mut VisualTestContext, p: Point<Pixels>, n: usize) {
    for k in 1..=n {
        press(cx, p, k, Modifiers::none());
        release(cx, p, k);
    }
    cx.run_until_parked();
}

fn at(cx: &mut VisualTestContext, view: &gpui::Entity<TextPage>, o: usize) -> Point<Pixels> {
    view.read_with(cx, |v, _| v.point_of(o).expect("drawn"))
}

fn selected(cx: &mut VisualTestContext, view: &gpui::Entity<TextPage>) -> String {
    view.read_with(cx, |v, _| v.text()[v.editor.sel.range()].to_owned())
}

#[test]
fn two_clicks_take_a_word_three_a_paragraph_four_a_block() {
    let org = "First line of para\nsecond line, here\n\n#+begin_src sh\nls\npwd\n#+end_src\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    let second = at(cx, &view, org.find("second").unwrap() + 2);
    clicks(cx, second, 2);
    assert_eq!(selected(cx, &view), "second");
    clicks(cx, second, 3);
    assert_eq!(selected(cx, &view), "First line of para\nsecond line, here");
    let pwd = at(cx, &view, org.find("pwd").unwrap() + 1);
    clicks(cx, pwd, 3);
    assert_eq!(selected(cx, &view), "pwd", "in code, a line");
    clicks(cx, pwd, 4);
    assert_eq!(selected(cx, &view), "#+begin_src sh\nls\npwd\n#+end_src");
}

#[test]
fn a_double_click_takes_punctuation_spaces_and_widgets_whole() {
    let org = "Wait... what?  ok <2026-11-28 Sat> *now*.\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    for (needle, k, word) in [("...", 1, "..."), ("  ok", 1, "  "), ("now", 1, "now")] {
        let p = at(cx, &view, org.find(needle).unwrap() + k);
        clicks(cx, p, 2);
        assert_eq!(selected(cx, &view), word, "double-clicking {needle:?}");
    }
    let date = org.find('<').unwrap();
    let p = at(cx, &view, date);
    clicks(cx, gpui::point(p.x + px(12.), p.y), 2);
    assert_eq!(selected(cx, &view), "<2026-11-28 Sat>", "a date pill whole");

    let mut cx = app();
    let (view, cx) = open(&mut cx, "* TODO Pack\n");
    cx.simulate_keystrokes("end");
    let chip = view.read_with(cx, |v, _| v.row_point(0, px(14.)).unwrap());
    clicks(cx, chip, 2);
    assert_eq!(selected(cx, &view), "TODO", "a state chip whole");
}

#[test]
fn dragging_and_shift_after_a_double_click_go_by_whole_words() {
    let org = "alpha beta gamma delta\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    let beta = at(cx, &view, org.find("beta").unwrap() + 1);
    press(cx, beta, 1, Modifiers::none());
    release(cx, beta, 1);
    press(cx, beta, 2, Modifiers::none());
    for (to, k, words) in [("gamma", 2, "beta gamma"), ("alpha", 1, "alpha beta")] {
        let p = at(cx, &view, org.find(to).unwrap() + k);
        cx.simulate_mouse_move(p, MouseButton::Left, Modifiers::none());
        assert_eq!(selected(cx, &view), words, "dragging to {to}");
    }
    release(cx, beta, 2);
    clicks(cx, beta, 2);
    let delta = at(cx, &view, org.find("delta").unwrap() + 2);
    press(cx, delta, 1, Modifiers::shift());
    release(cx, delta, 1);
    assert_eq!(selected(cx, &view), "beta gamma delta");
}

#[test]
fn a_click_off_the_text_lands_on_the_nearest_row_at_the_nearest_x() {
    let org = "Short\n\n#+begin_src sh\nls -la\n#+end_src\n\nA longer paragraph line\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    let rows = view.read_with(cx, |v, _| v.rows());
    let origin = view.read_with(cx, |v, _| {
        let (t, h) = v.rows()[0];
        v.row_point(0, px(0.)).unwrap() - point(px(0.), t + h / 2.)
    });
    let sel_at = |cx: &mut VisualTestContext, p: Point<Pixels>| {
        cx.simulate_click(p, Modifiers::none());
        cx.run_until_parked();
        view.read_with(cx, |v, _| v.editor.sel)
    };
    let mut gaps = 0;
    for n in 0..rows.len() - 1 {
        for x in [px(-40.), px(3.), px(20.), px(650.)] {
            let (top, h) = view.read_with(cx, |v, _| v.rows()[n]);
            let mid = sel_at(cx, origin + point(x, top + h / 2.));
            // Entering a block may reveal its source and move the rows.
            let now = view.read_with(cx, |v, _| v.rows());
            let ((top, h), (next, _)) = (now[n], now[n + 1]);
            if next - (top + h) > px(4.) {
                gaps += 1;
                let gap = origin + point(x, top + h + px(1.));
                assert_eq!(sel_at(cx, gap), mid, "just below row {n} at {x:?}");
            }
            if n == 0 {
                let above = origin + point(x, top - px(6.));
                assert_eq!(sel_at(cx, above), mid, "above the first row at {x:?}");
            }
        }
    }
    assert!(gaps > 0, "the note has space between some blocks");
    let p = view.read_with(cx, |v, _| v.row_point(0, px(650.)).unwrap());
    assert_eq!(sel_at(cx, p).head, "Short".len(), "right of a short row");
    let p = view.read_with(cx, |v, _| v.row_point(0, px(-60.)).unwrap());
    assert_eq!(sel_at(cx, p).head, 0, "left of the column");
    let (top, h) = *view.read_with(cx, |v, _| v.rows()).last().unwrap();
    let below = origin + point(px(20.), top + h + px(80.));
    assert_eq!(sel_at(cx, below).head, org.len(), "below the end");
}

#[test]
fn a_drag_past_the_bottom_edge_scrolls_and_selects_on() {
    let org: String = (0..120).map(|n| format!("Line {n}\n")).collect();
    let mut cx = app();
    let clock = cx.executor();
    let (view, cx) = open(&mut cx, &org);
    let from = view.read_with(cx, |v, _| v.row_point(0, px(10.)).unwrap());
    press(cx, from, 1, Modifiers::none());
    let edge = point(from.x, px(830.));
    cx.simulate_mouse_move(edge, MouseButton::Left, Modifiers::none());
    let before = view.read_with(cx, |v, _| v.editor.sel.head);
    clock.advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    let (scroll, head) = view.read_with(cx, |v, _| (v.scroll_top(), v.editor.sel.head));
    assert!(scroll > px(100.), "scrolled {scroll:?}");
    assert!(head > before, "the selection followed: {before} -> {head}");
    release(cx, edge, 1);
    clock.advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |v, _| v.scroll_top()),
        scroll,
        "stops on release"
    );
}

fn right_click(cx: &mut VisualTestContext, p: Point<Pixels>) {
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
}

fn control(cx: &mut VisualTestContext, name: &str) -> gpui::Bounds<Pixels> {
    cx.update(|_, cx| ui_kit::Controls::get(cx, name))
        .unwrap_or_else(|| panic!("{name} drawn"))
}

#[test]
fn the_edit_menu_opens_on_the_press_before_the_release() {
    let org = "Copy this text.\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    let p = at(cx, &view, org.find("this").unwrap() + 2);
    cx.simulate_event(MouseDownEvent {
        position: p,
        modifiers: Modifiers::none(),
        button: MouseButton::Right,
        click_count: 1,
        first_mouse: false,
    });
    cx.run_until_parked();
    assert!(
        view.read_with(cx, |v, _| v.context_commands()).is_some(),
        "open while the button is still down"
    );
    let menu = control(cx, "menu");
    assert!((menu.left() - p.x).abs() < px(2.) && (menu.top() - p.y).abs() < px(2.));
    cx.simulate_event(MouseUpEvent {
        position: p,
        modifiers: Modifiers::none(),
        button: MouseButton::Right,
        click_count: 1,
    });
    cx.run_until_parked();
    assert!(
        view.read_with(cx, |v, _| v.context_commands()).is_some(),
        "the release leaves it open"
    );
}

#[test]
fn the_edit_menu_works_on_the_selection_it_was_opened_on() {
    let org = "Copy this text.\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    let this = at(cx, &view, org.find("this").unwrap() + 2);
    clicks(cx, this, 2);
    right_click(cx, this);
    assert_eq!(
        selected(cx, &view),
        "this",
        "a press inside keeps the selection"
    );
    let menu = control(cx, "menu");
    assert!((menu.left() - this.x).abs() < px(2.) && (menu.top() - this.y).abs() < px(2.));
    let offered = view.read_with(cx, |v, _| v.context_commands()).unwrap();
    assert_eq!(
        offered,
        [
            ("Cut", true),
            ("Copy", true),
            ("Paste", false),
            ("Select all", true)
        ]
    );
    let copy = control(cx, "menu-Copy");
    cx.simulate_click(copy.center(), Modifiers::none());
    cx.run_until_parked();
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
    assert_eq!(copied.as_deref(), Some("this"));
    assert!(view.read_with(cx, |v, _| v.context_commands()).is_none());

    let end = org.find('.').unwrap();
    let p = at(cx, &view, end);
    right_click(cx, p);
    assert_eq!(view.read_with(cx, |v, _| v.editor.sel.range()), end..end);
    let offered = view.read_with(cx, |v, _| v.context_commands()).unwrap();
    assert_eq!(
        &offered[..3],
        [("Cut", false), ("Copy", false), ("Paste", true)]
    );
    let cut = control(cx, "menu-Cut");
    cx.simulate_click(cut.center(), Modifiers::none());
    assert!(
        view.read_with(cx, |v, _| v.context_commands()).is_some(),
        "Cut is off"
    );
    cx.simulate_keystrokes("down enter");
    assert_eq!(
        view.read_with(cx, |v, _| v.text().to_owned()),
        "Copy this textthis.\n"
    );
    right_click(cx, this);
    cx.simulate_keystrokes("escape");
    assert!(view.read_with(cx, |v, _| v.context_commands()).is_none());
}
