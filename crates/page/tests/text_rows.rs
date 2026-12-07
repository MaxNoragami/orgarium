//! Every source line gets a row with the height its look gives, even when it shows nothing, so arrows, clicks, caret, and selection reach it.
mod common;
use common::{app, caret_line, open, put_caret};
use gpui::{Modifiers, Pixels, px};
use note_page::style;
use org_text::{Look, Selection};

#[test]
fn every_empty_block_gets_a_row_with_its_looks_height() {
    let org = "#+title:\n#+empty:\n* TODO\n** \n- \n- [ ] \n#+begin_quote\n#+end_quote\nAfter\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    put_caret(&view, cx, org.find("After").unwrap());
    let rows = view.read_with(cx, |v, _| v.rows());
    let expected: [Pixels; 9] = [
        style::block_style(Look::Title).line_height,
        style::block_style(Look::Setting).line_height,
        style::heading(1).line_height,
        style::heading(2).line_height,
        style::block_style(Look::Item).line_height,
        style::block_style(Look::Item).line_height,
        style::block_style(Look::QuoteOpen).line_height,
        style::block_style(Look::QuoteClose).line_height,
        style::block_style(Look::Paragraph).line_height,
    ];
    let heights: Vec<Pixels> = rows.iter().take(expected.len()).map(|r| r.1).collect();
    assert_eq!(heights, expected, "a row of its look's height per line");
}

#[test]
fn up_and_down_stop_on_titleless_headings_and_empty_list_items() {
    let org = "Before\n* TODO\n* \n** TODO [#A]\n* :work:\n- \n- [ ] \n1. \nAfter\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    put_caret(&view, cx, org.find("After").unwrap());
    for line in (0..8).rev() {
        cx.simulate_keystrokes("up");
        cx.run_until_parked();
        assert_eq!(caret_line(&view, cx, org), line, "Up to line {line}");
    }
    for line in 1..=8 {
        cx.simulate_keystrokes("down");
        cx.run_until_parked();
        assert_eq!(caret_line(&view, cx, org), line, "Down to line {line}");
    }
}

#[test]
fn clicking_a_titleless_heading_or_empty_list_item_opens_it_for_typing() {
    let cases = [
        ("Before\n* TODO\nAfter\n", "* TODO", " Task", "* TODO Task"),
        ("Before\n* \nAfter\n", "* ", "Title", "* Title"),
        ("Before\n- \nAfter\n", "- ", "item", "- item"),
    ];
    for (org, shown, typed, after) in cases {
        let mut cx = app();
        let (view, cx) = open(&mut cx, org);
        put_caret(&view, cx, org.find("After").unwrap());
        let p = view.read_with(cx, |v, _| v.row_point(1, px(240.)).unwrap());
        cx.simulate_click(p, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(caret_line(&view, cx, org), 1, "{org:?}: click lands on row");
        assert_eq!(
            view.read_with(cx, |v, _| v.shown_at(org.find('\n').unwrap() + 1)),
            shown,
            "{org:?}: opens its source"
        );
        cx.simulate_input(typed);
        cx.run_until_parked();
        assert_eq!(
            view.read_with(cx, |v, _| v.text().lines().nth(1).unwrap().to_owned()),
            after,
            "{org:?}: typing appends to the line"
        );
    }
}

#[test]
fn caret_and_selection_marks_show_on_titleless_headings_and_empty_list_items() {
    let org = "Before\n* TODO\n* \n- \nAfter\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    let todo = org.find("* TODO").unwrap();
    let bare = org.find("* \n").unwrap();
    let item = org.find("- \n").unwrap();
    let after = org.find("After").unwrap();
    put_caret(&view, cx, after);

    let (rows, todo_chip, lefts) =
        view.read_with(cx, |v, _| (v.rows(), v.chip_boxes()[0], v.row_lefts()));
    for (row, at, name) in [
        (1, todo + 6, "* TODO"),
        (2, bare + 2, "* "),
        (3, item + 2, "- "),
    ] {
        let p = view
            .read_with(cx, |v, _| v.point_of(at).map(|p| v.to_page_point(p)))
            .unwrap_or_else(|| panic!("caret mark on {name}"));
        let (top, h) = rows[row];
        assert!(
            top <= p.y && p.y < top + h,
            "{name}: caret {p:?} inside row ({top:?}, {h:?})"
        );
        assert!(
            (p.x - lefts[row]).abs() < px(0.5),
            "{name}: caret x {:?} at row left {:?}",
            p.x,
            lefts[row]
        );
    }
    assert!(
        lefts[1] > todo_chip.right(),
        "* TODO caret sits right of its chip: {:?} vs {:?}",
        lefts[1],
        todo_chip.right()
    );
    assert!(lefts[3] > lefts[2], "empty list item sits at item indent");

    view.update(cx, |v, cx| {
        v.editor.set_selection(Selection {
            anchor: 0,
            head: org.len(),
        });
        cx.notify();
    });
    cx.run_until_parked();
    let boxes = view.read_with(cx, |v, _| v.selection_boxes());
    for (row, name) in [(1, "* TODO"), (2, "* "), (3, "- ")] {
        let (top, h) = rows[row];
        let b = boxes
            .iter()
            .find(|b| (b[1] - top).abs() < px(0.5))
            .unwrap_or_else(|| panic!("selection box on {name} at {top:?}: {boxes:?}"));
        assert!(
            ((b[3] - b[1]) - h).abs() < px(0.5),
            "{name}: selection height {:?} matches row {h:?}",
            b[3] - b[1]
        );
        assert!(
            (b[0] - lefts[row]).abs() < px(0.5),
            "{name}: selection left {:?} matches row left {:?}",
            b[0],
            lefts[row]
        );
    }
}
