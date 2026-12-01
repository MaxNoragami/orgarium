//! The settings block as drawn, as it opens, under the pointer, and under clicks and the arrow keys.
mod common;
use common::{app, block_heights, caret_line, open, put_caret};
use gpui::{Entity, Modifiers, Pixels, VisualTestContext, px};
use note_page::TextPage;
use org_text::Selection;

const NOTE: &str = "#+title: Trip\n#+AUTHOR: me\n#+date: <2026-11-28 Sat>\n#+filetags: :travel:boat:\n\nBody text.\n";

fn labels(view: &Entity<TextPage>, cx: &mut VisualTestContext) -> Vec<String> {
    view.read_with(cx, |v, _| {
        (v.chips_painted().iter())
            .map(|c| c.0.to_string())
            .collect()
    })
}

#[test]
fn the_settings_show_a_page_title_and_rows_of_keys_and_values() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, NOTE);
    view.update(cx, |v, _| v.record_chips());
    put_caret(&view, cx, NOTE.len());
    let keys = ["AUTHOR", "date", "filetags", "travel", "boat"];
    assert_eq!(
        labels(&view, cx),
        keys,
        "keys as written, and tags as chips"
    );
    let (texts, lefts) = view.read_with(cx, |v, _| (v.row_texts(), v.row_lefts()));
    assert_eq!(texts[..2], ["Trip", "me"]);
    assert_eq!(lefts[0], px(0.), "the title at the body's left edge");
    assert!(lefts[1] > px(80.), "a value right of the key column");
    let h = block_heights(&view, cx);
    assert_eq!(h[0], px(40.), "the title is large");
    assert!(
        h[1..4].iter().all(|h| *h >= px(28.)),
        "rows of 28 px: {h:?}"
    );
    let pills = view.read_with(cx, |v, _| v.pills_drawn());
    assert_eq!(pills.len(), 1, "the date is a pill");
    assert_eq!(view.read_with(cx, |v, _| v.text().to_owned()), NOTE);
}

#[test]
fn a_note_without_a_title_shows_none() {
    let org = "#+author: me\n\nBody\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    put_caret(&view, cx, org.len());
    let texts = view.read_with(cx, |v, _| v.row_texts());
    assert_eq!(texts, ["me", "", "Body", ""]);
    assert_eq!(block_heights(&view, cx)[0], px(28.));
}

#[test]
fn keywords_below_other_text_are_org_text() {
    let org = "Body\n#+author: me\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    put_caret(&view, cx, 0);
    assert_eq!(view.read_with(cx, |v, _| v.shown_at(5)), "#+author: me");
}

#[test]
fn a_setting_under_the_pointer_is_tinted() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, NOTE);
    put_caret(&view, cx, NOTE.len());
    let me = view.read_with(cx, |v, _| v.point_of(NOTE.find("me").unwrap()).unwrap());
    cx.simulate_mouse_move(me, None, Modifiers::none());
    cx.run_until_parked();
    let (tint, boxes) = view.read_with(cx, |v, _| (v.hover_tint(), v.block_boxes()));
    let tint = tint.expect("a tint behind the row");
    assert_eq!((tint.top(), tint.size.height), boxes[1]);
    view.update(cx, |v, cx| {
        v.record_chips();
        cx.notify();
    });
    cx.run_until_parked();
    let (painted, chips) = view.read_with(cx, |v, _| (v.chips_painted().to_vec(), v.chip_boxes()));
    let key = painted
        .iter()
        .find(|c| c.0.as_ref() == "AUTHOR")
        .expect("the key");
    assert_eq!(key.2.a, 0., "the key has no fill over the tint");
    let row = boxes[1].0 + boxes[1].1 / 2.;
    assert_eq!(chips[0].center().y, row, "the key is centred on its row");
    let body = view.read_with(cx, |v, _| v.point_of(NOTE.find("Body").unwrap()).unwrap());
    cx.simulate_mouse_move(body, None, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.hover_tint()), None);
}

#[test]
fn a_click_on_a_value_puts_the_caret_there_and_opens_the_block() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, NOTE);
    put_caret(&view, cx, NOTE.len());
    let at = NOTE.find("me").unwrap() + 1;
    let p = view.read_with(cx, |v, _| v.point_of(at).unwrap());
    cx.simulate_click(p, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |v, _| v.editor.sel),
        Selection::caret(at)
    );
    assert_eq!(view.read_with(cx, |v, _| v.shown_at(0)), "#+title: Trip");
    assert_eq!(view.read_with(cx, |v, _| v.point_of(at).unwrap()), p);
}

#[test]
fn a_click_on_a_key_puts_the_caret_on_the_key() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, NOTE);
    put_caret(&view, cx, NOTE.len());
    let p = view.read_with(cx, |v, _| v.chip_point(1, 0).unwrap());
    let line = NOTE.find("#+AUTHOR").unwrap();
    let inside = |cx: &mut VisualTestContext| {
        let head = view.read_with(cx, |v, _| v.editor.sel.head);
        (line + 3..line + "#+AUTHOR".len()).contains(&head)
    };
    cx.simulate_click(p, Modifiers::none());
    cx.run_until_parked();
    assert!(inside(cx), "the caret on the key");
    assert_eq!(view.read_with(cx, |v, _| v.shown_at(line)), "#+AUTHOR: me");
}

#[test]
fn a_click_on_a_file_tag_puts_the_caret_in_it() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, NOTE);
    put_caret(&view, cx, NOTE.len());
    let p = view.read_with(cx, |v, _| v.chip_point(3, 2).unwrap());
    cx.simulate_click(p, Modifiers::none());
    cx.run_until_parked();
    let at = NOTE.find("boat").unwrap();
    assert_eq!(
        view.read_with(cx, |v, _| v.editor.sel),
        Selection::caret(at)
    );
    let shown = view.read_with(cx, |v, _| v.shown_at(at));
    assert_eq!(shown, "#+filetags: :travel:boat:");
}

#[test]
fn a_click_on_a_file_tag_lands_at_the_start_of_its_name() {
    for (org, name, chip) in [
        ("#+filetags: :a: b\n\nBody\n", "b", 2),
        ("#+filetags: ::foo::\n\nBody\n", "foo", 1),
    ] {
        let mut cx = app();
        let (view, cx) = open(&mut cx, org);
        put_caret(&view, cx, org.len());
        let p = view.read_with(cx, |v, _| v.chip_point(0, chip).unwrap());
        cx.simulate_click(p, Modifiers::none());
        cx.run_until_parked();
        let at = org.find(name).unwrap();
        assert_eq!(
            view.read_with(cx, |v, _| v.editor.sel),
            Selection::caret(at),
            "{org:?}"
        );
    }
}

#[test]
fn up_and_down_stop_on_every_setting_even_without_text() {
    let org = "#+title: A\n#+filetags: :work:\n#+empty:\nBody\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    put_caret(&view, cx, org.find("Body").unwrap());
    for line in [2, 1, 0] {
        cx.simulate_keystrokes("up");
        cx.run_until_parked();
        assert_eq!(caret_line(&view, cx, org), line, "Up");
    }
    for line in [1, 2, 3] {
        cx.simulate_keystrokes("down");
        cx.run_until_parked();
        assert_eq!(caret_line(&view, cx, org), line, "Down");
    }
}

#[test]
fn an_empty_title_has_a_row_to_click() {
    let org = "#+title:\n#+author: me\n\nBody\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    put_caret(&view, cx, org.len());
    let rows = view.read_with(cx, |v, _| v.rows());
    assert_eq!(rows[0].1, px(40.), "the title's row");
    let p = view.read_with(cx, |v, _| v.row_point(0, px(4.)).unwrap());
    cx.simulate_click(p, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(caret_line(&view, cx, org), 0);
    assert_eq!(view.read_with(cx, |v, _| v.shown_at(0)), "#+title:");
}

#[test]
fn a_click_beside_file_tags_puts_the_caret_at_the_value() {
    let org = "#+title: A\n#+filetags: :work:\n\nBody\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    put_caret(&view, cx, org.len());
    let p = view.read_with(cx, |v, _| v.row_point(1, px(600.)).unwrap());
    cx.simulate_click(p, Modifiers::none());
    cx.run_until_parked();
    let at = org.find(":work:").unwrap();
    assert_eq!(
        view.read_with(cx, |v, _| v.editor.sel),
        Selection::caret(at)
    );
}

/// Where the value of the setting on `line` starts, and where its key's `#+` starts, in the window.
fn key_and_value(
    view: &Entity<TextPage>,
    cx: &mut VisualTestContext,
    org: &str,
    line: &str,
) -> (Pixels, Pixels) {
    let at = org.find(line).unwrap();
    let key = at + line.find("#+").unwrap();
    let value = at + line.find(": ").unwrap() + 2;
    view.read_with(cx, |v, _| {
        (v.point_of(key).unwrap().x, v.point_of(value).unwrap().x)
    })
}

const KEYS: &str = "#+title: T\n#+AUTHOR: me\n#+date: today\n   #+indented: yes\n#+a_very_long_custom_keyword_name: me\n\nBody\n";

#[test]
fn values_stay_in_their_column_whatever_the_key() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, KEYS);
    put_caret(&view, cx, KEYS.len());
    let lines = [
        "#+AUTHOR: me",
        "#+date: today",
        "   #+indented: yes",
        "#+a_very_long_custom_keyword_name: me",
    ];
    let values: Vec<Pixels> = lines
        .iter()
        .map(|l| key_and_value(&view, cx, KEYS, l).1)
        .collect();
    assert!(
        values.windows(2).all(|w| w[0] == w[1]),
        "one value column: {values:?}"
    );
    let keys = view.read_with(cx, |v, _| v.chip_boxes());
    let column = view.read_with(cx, |v, _| v.row_lefts()[1]);
    for k in &keys {
        assert!(
            k.right() < column,
            "a key's box ends before the value: {k:?} {column:?}"
        );
    }
    put_caret(&view, cx, 0);
    let open: Vec<(Pixels, Pixels)> = lines
        .iter()
        .map(|l| key_and_value(&view, cx, KEYS, l))
        .collect();
    assert!(
        open.iter().all(|(_, v)| *v == values[0]),
        "values do not move: {open:?}"
    );
    let (first, _) = open[0];
    assert_eq!(open[1].0, first, "open keys start at one x");
    assert!(
        open[2].0 > first,
        "an indented key keeps its indent after that x"
    );
    assert!(
        open[3].0 < first,
        "a key wider than the column starts left of it"
    );
}

#[test]
fn a_key_wider_than_its_column_is_cut_with_an_ellipsis() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, KEYS);
    view.update(cx, |v, _| v.record_chips());
    put_caret(&view, cx, KEYS.len());
    let labels = labels(&view, cx);
    assert_eq!(labels[..3], ["AUTHOR", "date", "indented"]);
    assert!(
        labels[3].starts_with("a_") && labels[3].ends_with('\u{2026}'),
        "{labels:?}"
    );
}

fn wheel(cx: &mut VisualTestContext, at: gpui::Point<Pixels>, dy: f32) {
    cx.simulate_event(gpui::ScrollWheelEvent {
        position: at,
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(dy))),
        modifiers: Modifiers::none(),
        touch_phase: gpui::TouchPhase::Moved,
    });
    cx.run_until_parked();
}

#[test]
fn the_tint_follows_the_page_under_a_still_pointer() {
    let org = format!(
        "#+title: T\n#+author: me\n\n{}",
        "Body line.\n\n".repeat(80)
    );
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    put_caret(&view, cx, org.len());
    view.update(cx, |v, cx| {
        v.editor.set_selection(Selection::caret(org.len()));
        cx.notify();
    });
    wheel(cx, gpui::point(px(450.), px(400.)), 10000.);
    let me = view.read_with(cx, |v, _| v.point_of(org.find("me").unwrap()).unwrap());
    let body = view.read_with(cx, |v, _| v.point_of(org.find("Body").unwrap()).unwrap());
    wheel(cx, me, -400.);
    cx.simulate_mouse_move(me, None, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |v, _| v.hover_tint()),
        None,
        "a body line under the pointer"
    );
    wheel(cx, me, 400.);
    assert!(
        view.read_with(cx, |v, _| v.hover_tint()).is_some(),
        "the setting came under it"
    );
    cx.simulate_mouse_move(body, None, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |v, _| v.hover_tint()),
        None,
        "and left it"
    );
}

#[test]
fn a_second_title_line_shows_as_a_title_row() {
    let org = "#+title: A\n#+title: B\n\nBody\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    view.update(cx, |v, _| v.record_chips());
    put_caret(&view, cx, org.len());
    assert_eq!(labels(&view, cx), ["title"]);
    let h = block_heights(&view, cx);
    assert_eq!((h[0], h[1]), (px(40.), px(28.)));
    put_caret(&view, cx, 0);
    assert_eq!(view.read_with(cx, |v, _| v.shown_at(11)), "#+title: B");
}

#[test]
fn file_tags_start_in_the_value_column() {
    let org = "#+author: me\n#+filetags: :work:play:\n\nBody\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    put_caret(&view, cx, org.len());
    let (chips, values) = view.read_with(cx, |v, _| (v.chip_boxes(), v.setting_value_xs()));
    let first_tag = chips.iter().find(|c| c.left() > px(0.)).unwrap();
    assert_eq!(first_tag.left(), values[0]);
}

#[test]
fn the_tint_leaves_a_setting_a_drag_leaves() {
    let org = "#+title: T\n#+author: me\n\nBody line.\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    put_caret(&view, cx, org.len());
    let me = view.read_with(cx, |v, _| v.point_of(org.find("me").unwrap()).unwrap());
    let body = view.read_with(cx, |v, _| {
        v.point_of(org.find("Body").unwrap() + 3).unwrap()
    });
    cx.simulate_mouse_move(me, None, Modifiers::none());
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.hover_tint()).is_some());
    cx.simulate_mouse_down(me, gpui::MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(body, Some(gpui::MouseButton::Left), Modifiers::none());
    cx.simulate_mouse_up(body, gpui::MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.hover_tint()), None);
}

#[test]
fn a_click_on_a_cut_keys_ellipsis_lands_at_the_keys_end() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, KEYS);
    put_caret(&view, cx, KEYS.len());
    let (center, boxes) = view.read_with(cx, |v, _| (v.chip_point(4, 0).unwrap(), v.chip_boxes()));
    let key = boxes[3];
    let p = center + gpui::point(key.size.width / 2. - px(9.), px(0.));
    cx.simulate_click(p, Modifiers::none());
    cx.run_until_parked();
    let name = "#+a_very_long_custom_keyword_name";
    let end = KEYS.find(name).unwrap() + name.len();
    assert_eq!(
        view.read_with(cx, |v, _| v.editor.sel),
        Selection::caret(end)
    );
}

#[test]
fn a_click_on_a_settings_date_opens_the_picker_and_leaves_the_settings_closed() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, NOTE);
    put_caret(&view, cx, NOTE.len());
    let at = NOTE.find('<').unwrap();
    let pill = view.read_with(cx, |v, _| v.pills_drawn()[0].center());
    cx.simulate_click(pill, Modifiers::none());
    cx.run_until_parked();
    assert!(
        view.read_with(cx, |v, _| v.is_picking()),
        "the picker opens"
    );
    let caret = view.read_with(cx, |v, _| v.editor.sel);
    assert_eq!(caret, Selection::caret(NOTE.len()), "the caret stays");
    let line = view.read_with(cx, |v, _| v.shown_at(at));
    assert_eq!(line, " Sat 28 Nov ", "the settings stay closed");
}
