//! Soft wraps on the text page: a selection is drawn on every row it takes in, each from the row's own range, and rows break only where a line may break, never inside code but after a space.
mod common;
use common::{app, open};
use gpui::{Entity, Modifiers, Pixels, VisualTestContext, px, size};
use note_page::TextPage;
use org_text::Selection;

fn paragraph() -> String {
    format!("{}\n", ["wrapping words"; 40].join(" "))
}

/// Where each row starts in the text, for a note that is one paragraph.
fn row_starts(view: &Entity<TextPage>, cx: &mut VisualTestContext) -> Vec<usize> {
    let rows = view.read_with(cx, |v, _| v.row_texts());
    let mut at = 0;
    let mut starts = Vec::new();
    for r in rows.iter().filter(|r| !r.is_empty()) {
        starts.push(at);
        at += r.len();
    }
    assert!(starts.len() >= 4, "the paragraph wraps: {rows:?}");
    starts
}

/// The page x of text offset `at`, drawn where a row starts.
fn x_of(view: &Entity<TextPage>, cx: &mut VisualTestContext, at: usize) -> Pixels {
    view.read_with(cx, |v, _| {
        v.point_of(at).unwrap().x - v.row_point(0, px(0.)).unwrap().x
    })
}

/// The selection's rectangles, top to bottom.
fn boxes(view: &Entity<TextPage>, cx: &mut VisualTestContext) -> Vec<[Pixels; 4]> {
    cx.run_until_parked();
    let mut b = view.read_with(cx, |v, _| v.selection_boxes());
    b.sort_by(|a, b| a[1].partial_cmp(&b[1]).unwrap());
    b
}

/// Row `n`'s box runs from `left` to at least `last`, the start of its last character; a space ending a wrapped row takes no width.
fn covers(b: [Pixels; 4], left: Pixels, last: Pixels, n: usize) {
    assert!(
        (b[0] - left).abs() < px(1.),
        "row {n} starts at {left:?}: {b:?}"
    );
    assert!(b[2] >= last - px(0.5), "row {n} reaches {last:?}: {b:?}");
}

#[test]
fn a_selection_over_three_wrapped_rows_tints_each_row() {
    let org = paragraph();
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    let s = row_starts(&view, cx);
    let (anchor, head) = (s[0] + 3, s[2] + 4);
    view.update(cx, |v, cx| {
        v.editor.set_selection(Selection { anchor, head });
        cx.notify();
    });
    let b = boxes(&view, cx);
    assert_eq!(b.len(), 3, "one box per row: {b:?}");
    covers(b[0], x_of(&view, cx, anchor), x_of(&view, cx, s[1] - 1), 0);
    covers(b[1], px(0.), x_of(&view, cx, s[2] - 1), 1);
    let head_x = x_of(&view, cx, head);
    covers(b[2], px(0.), head_x - px(1.), 2);
    assert!((b[2][2] - head_x).abs() < px(1.), "row 2 ends at the head");
}

#[test]
fn three_clicks_on_a_wrapped_paragraph_tint_every_row() {
    let org = paragraph();
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    let s = row_starts(&view, cx);
    let p = view.read_with(cx, |v, _| v.row_point(1, px(100.)).unwrap());
    for n in 1..=3 {
        cx.simulate_event(gpui::MouseDownEvent {
            position: p,
            button: gpui::MouseButton::Left,
            modifiers: Modifiers::none(),
            click_count: n,
            first_mouse: false,
        });
        cx.simulate_event(gpui::MouseUpEvent {
            position: p,
            button: gpui::MouseButton::Left,
            modifiers: Modifiers::none(),
            click_count: n,
        });
    }
    let b = boxes(&view, cx);
    assert_eq!(b.len(), s.len(), "every row: {b:?}");
    let ends = s.iter().skip(1).copied().chain([org.len() - 1]);
    for (n, end) in ends.enumerate() {
        covers(b[n], px(0.), x_of(&view, cx, end - 1), n);
    }
}

#[test]
fn shift_end_to_a_soft_wrap_tints_that_row_only() {
    let org = paragraph();
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    let s = row_starts(&view, cx);
    view.update(cx, |v, cx| {
        v.editor.set_selection(Selection::caret(s[1]));
        cx.notify();
    });
    cx.simulate_keystrokes("shift-end");
    let sel = view.read_with(cx, |v, _| v.editor.sel);
    assert_eq!(sel.range(), s[1]..s[2], "the row, up to its wrap");
    let b = boxes(&view, cx);
    assert_eq!(b.len(), 1, "one row: {b:?}");
    covers(b[0], px(0.), x_of(&view, cx, s[2] - 1), 1);
    let rows = view.read_with(cx, |v, _| v.rows());
    assert_eq!(b[0][1], rows[1].0, "on the row the caret ends on");
}

#[test]
fn code_breaks_only_after_a_space_at_any_width() {
    let org = "To try the page, run ~cargo run -p note-page --example text_page -- path/to/note.org~ with a path such as ~path/to/note.org~ and settings such as ~#+filetags~ near the edge of the column.\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    for w in (420..=900).step_by(12) {
        cx.simulate_resize(size(px(w as f32), px(800.)));
        cx.run_until_parked();
        let rows = view.read_with(cx, |v, _| v.row_texts());
        let text: Vec<&String> = rows.iter().filter(|r| !r.is_empty()).collect();
        for r in &text[..text.len() - 1] {
            assert!(
                r.ends_with(' '),
                "at {w} px a row ends inside a word: {rows:?}"
            );
        }
    }
}

#[test]
fn a_date_at_the_wrap_moves_whole_and_its_pill_opens_the_picker() {
    let org = "We meet by the old boathouse on the river bank on <2026-11-28 Sat> and then we paddle on together.\n";
    let date = org.find('<').unwrap();
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    for w in (380..=900).step_by(6) {
        cx.simulate_resize(size(px(w as f32), px(800.)));
        cx.simulate_keystrokes("ctrl-end");
        cx.run_until_parked();
        let p = view.read_with(cx, |v, _| {
            let at = v.point_of(date).unwrap();
            gpui::point(at.x + px(8.), at.y)
        });
        cx.simulate_click(p, Modifiers::none());
        cx.run_until_parked();
        let open = view.read_with(cx, |v, _| v.is_picking());
        assert!(open, "at {w} px the date's pill opens the picker");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
    }
    assert_eq!(view.read_with(cx, |v, _| v.text().to_owned()), org);
}

#[test]
fn opening_a_marker_keeps_an_overlong_first_word_on_its_row() {
    let org = format!("- {} end\n\nEnd.\n", "x".repeat(200));
    let text = 2;
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    let at = |cx: &mut VisualTestContext, caret: usize| {
        view.update(cx, |v, cx| {
            v.editor.set_selection(Selection::caret(caret));
            cx.notify();
        });
        cx.run_until_parked();
        view.read_with(cx, |v, _| (v.point_of(text + 1).unwrap(), v.rows()))
    };
    let away = at(cx, org.len());
    let open = at(cx, text);
    assert_eq!(open, away, "the word stays where it was drawn");
}

#[test]
fn a_date_pill_breaks_before_itself_and_wraps_flush_under_a_todo_chip() {
    let org = "** TODO buy coffee <2026-12-10 Thu 07:10 +1w>\n** plain heading\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    cx.simulate_resize(size(px(400.), px(800.)));
    cx.simulate_keystrokes("ctrl-end");
    cx.run_until_parked();
    let rows = view.read_with(cx, |v, _| v.row_texts());
    assert_eq!(
        rows[0].trim_end(),
        "buy coffee",
        "buy and coffee stay together before the date pill: {rows:?}"
    );
    assert!(
        rows[1].contains("Thu"),
        "the date pill wraps onto row 1: {rows:?}"
    );
    let (buy_x, date_x, plain_x) = view.read_with(cx, |v, _| {
        (
            v.point_of(org.find("buy").unwrap()).unwrap().x,
            v.point_of(org.find('<').unwrap()).unwrap().x,
            v.point_of(org.find("plain").unwrap()).unwrap().x,
        )
    });
    assert!(
        buy_x > plain_x + px(30.),
        "row 0 starts after the TODO chip: buy={buy_x:?}, plain={plain_x:?}"
    );
    assert!(
        (date_x - plain_x).abs() < px(1.),
        "wrapped row 1 aligns flush under the TODO chip: date={date_x:?}, plain={plain_x:?}"
    );
}
