//! Wrapped lines in a code block keep their leading indentation on continuation rows, capped so deeply indented lines still have room to wrap.
mod common;
use common::{app, open, put_caret};
use gpui::{Entity, Modifiers, Pixels, VisualTestContext, px, size};
use note_page::TextPage;
use org_text::Selection;

/// The selection's rectangles, top to bottom.
fn boxes(view: &Entity<TextPage>, cx: &mut VisualTestContext) -> Vec<[Pixels; 4]> {
    cx.run_until_parked();
    let mut b = view.read_with(cx, |v, _| v.selection_boxes());
    b.sort_by(|a, b| a[1].partial_cmp(&b[1]).unwrap());
    b
}

/// The range of rows belonging to a wrapped code line that starts with `needle` and ends with `stop`.
fn wrapped_code_rows(
    view: &Entity<TextPage>,
    cx: &mut VisualTestContext,
    needle: &str,
    stop: &str,
) -> (usize, usize) {
    let texts = view.read_with(cx, |v, _| v.row_texts());
    let first = texts
        .iter()
        .position(|t| t.contains(needle))
        .unwrap_or_else(|| panic!("row with {needle:?} in {texts:?}"));
    let end = texts[first..]
        .iter()
        .position(|t| t.contains(stop))
        .map(|n| first + n + 1)
        .unwrap_or_else(|| panic!("row with {stop:?} in {texts:?}"));
    assert!(
        end - first >= 2,
        "expected wrapping for {needle:?}: {texts:?}"
    );
    (first, end)
}

#[test]
fn a_wrapped_indented_code_line_aligns_continuation_rows_under_its_indent() {
    let spaces = format!("    let spaced = call({});", ["arg"; 28].join(", "));
    let tabbed = format!("\tfmt.Println({});", ["word"; 28].join(", "));
    let flush = format!("fn top({}) {{}}", ["param"; 28].join(", "));
    let org = format!("#+begin_src rust\n{spaces}\n{tabbed}\n{flush}\n#+end_src\n\nEnd.\n");
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    put_caret(&view, cx, org.len());

    let (lefts, edge) = view.read_with(cx, |v, _| {
        let edge = v
            .to_page_point(v.point_of(org.find("fn top").unwrap()).unwrap())
            .x;
        (v.row_lefts(), edge)
    });
    for (needle, stop, label) in [
        ("let spaced", ");", "space-indented"),
        ("fmt.Println", ");", "tab-indented"),
    ] {
        let (first, end) = wrapped_code_rows(&view, cx, needle, stop);
        let indent_x = view.read_with(cx, |v, _| {
            v.to_page_point(v.point_of(org.find(needle).unwrap()).unwrap())
                .x
        });
        assert!(indent_x > edge + px(15.), "{label} is indented");
        for (r, &left) in lefts.iter().enumerate().take(end).skip(first + 1) {
            assert!(
                (left - indent_x).abs() < px(0.5),
                "{label} row {r} aligns under indent {indent_x:?}, got {left:?}"
            );
        }
    }
    let (first, end) = wrapped_code_rows(&view, cx, "fn top", "{}");
    for (r, &left) in lefts.iter().enumerate().take(end).skip(first + 1) {
        assert!(
            (left - edge).abs() < px(0.5),
            "unindented code row {r} stays at block edge {edge:?}, got {left:?}"
        );
    }
}

#[test]
fn wrapped_code_in_a_list_item_aligns_under_its_indent_even_when_common_indent_opens() {
    let nested = format!("    run_cmd({});", ["flag"; 28].join(", "));
    let tabbed = format!("  \ttab_cmd({});", ["item"; 28].join(", "));
    let org =
        format!("- item\n\n  #+begin_src sh\n  top\n{nested}\n{tabbed}\n  #+end_src\n\nEnd.\n");
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    put_caret(&view, cx, org.len());

    let check = |cx: &mut VisualTestContext, when: &str| {
        let lefts = view.read_with(cx, |v, _| v.row_lefts());
        for needle in ["run_cmd", "tab_cmd"] {
            let (first, end) = wrapped_code_rows(&view, cx, needle, ");");
            let indent_x = view.read_with(cx, |v, _| {
                v.to_page_point(v.point_of(org.find(needle).unwrap()).unwrap())
                    .x
            });
            for (r, &left) in lefts.iter().enumerate().take(end).skip(first + 1) {
                assert!(
                    (left - indent_x).abs() < px(0.5),
                    "{when} {needle} row {r}: {left:?} vs {indent_x:?}"
                );
            }
        }
    };
    check(cx, "closed");
    put_caret(&view, cx, org.find(&nested).unwrap());
    check(cx, "revealed");
}

#[test]
fn a_deeply_indented_code_line_caps_continuation_indent_and_stays_inside_the_column() {
    let deep = format!("{}deep_call({});", " ".repeat(64), ["value"; 24].join(", "));
    let org = format!("#+begin_src rust\n{deep}\n#+end_src\n\nEnd.\n");
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    for width in [900., 420.] {
        cx.simulate_resize(size(px(width), px(800.)));
        put_caret(&view, cx, org.len());
        let texts = view.read_with(cx, |v, _| v.row_texts());
        let first = 1;
        let end = texts[first..]
            .iter()
            .position(|t| t.contains(");"))
            .map(|n| first + n + 1)
            .unwrap_or_else(|| panic!("end of deep line at {width} px: {texts:?}"));
        assert!(end - first >= 2, "at {width} px line wraps: {texts:?}");
        let (lefts, col_w, block_left) = view.read_with(cx, |v, _| {
            (v.row_lefts(), v.column_width(), v.row_lefts()[first])
        });
        for (r, &left) in lefts.iter().enumerate().take(end).skip(first + 1) {
            assert!(
                left > block_left,
                "at {width} px row {r} keeps a capped indent"
            );
            assert!(
                left <= block_left + col_w / 2. + px(1.),
                "at {width} px row {r} caps indent: {left:?} vs col {col_w:?}"
            );
        }
        let line_start = org.find(&deep).unwrap();
        view.update(cx, |v, cx| {
            v.editor.set_selection(Selection {
                anchor: line_start,
                head: line_start + deep.len(),
            });
            cx.notify();
        });
        for b in boxes(&view, cx) {
            assert!(
                b[2] <= col_w + px(1.),
                "at {width} px wrapped selection stays inside column {col_w:?}: {b:?}"
            );
        }
    }
}

#[test]
fn caret_clicks_and_arrows_follow_wrapped_indented_code_rows() {
    let line = format!("      let result = compute({});", ["alpha"; 26].join(", "));
    let org = format!("#+begin_src rust\n{line}\n#+end_src\n\nEnd.\n");
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    put_caret(&view, cx, org.len());

    let (first, _) = wrapped_code_rows(&view, cx, "let result", ");");
    let row0_text = view.read_with(cx, |v, _| v.row_texts()[first].clone());
    let line_start = org.find(&line).unwrap();
    let row0_first_char = line_start + 6;
    let row1_start = line_start + row0_text.len();

    let (indent_x, row1_caret_x) = view.read_with(cx, |v, _| {
        (
            v.point_of(row0_first_char).unwrap().x,
            v.point_of(row1_start).unwrap().x,
        )
    });
    assert!(
        (row1_caret_x - indent_x).abs() < px(0.5),
        "caret at start of row 1 aligns with row 0 indent: {row1_caret_x:?} vs {indent_x:?}"
    );

    put_caret(&view, cx, row0_first_char);
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |v, _| v.editor.sel.head),
        row1_start,
        "Down lands on continuation row's start"
    );
    cx.simulate_keystrokes("up");
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |v, _| v.editor.sel.head),
        row0_first_char,
        "Up returns to row 0's first non-space char"
    );

    let click_indent = view.read_with(cx, |v, _| v.row_point(first + 1, px(4.)).unwrap());
    cx.simulate_click(click_indent, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |v, _| v.editor.sel.head),
        row1_start,
        "click in continuation indent lands at row 1 start"
    );

    let target = row1_start + 3;
    let click_char = view.read_with(cx, |v, _| v.grapheme_box(target).unwrap().center());
    cx.simulate_click(click_char, Modifiers::none());
    cx.run_until_parked();
    let landed = view.read_with(cx, |v, _| v.editor.sel.head);
    assert!(
        landed == target || landed == target + 1,
        "click on row 1 char landed at {landed}, expected {target}..={}",
        target + 1
    );
}

#[test]
fn selection_on_a_wrapped_indented_code_line_starts_continuation_boxes_at_its_indent() {
    let line = format!("      let result = compute({});", ["alpha"; 26].join(", "));
    let org = format!("#+begin_src rust\n{line}\n#+end_src\n\nEnd.\n");
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    put_caret(&view, cx, org.len());

    let (first, end) = wrapped_code_rows(&view, cx, "let result", ");");
    let row0_text = view.read_with(cx, |v, _| v.row_texts()[first].clone());
    let line_start = org.find(&line).unwrap();
    let row0_first_char = line_start + 6;
    let sel_end = line_start + row0_text.len() + 5;

    view.update(cx, |v, cx| {
        v.editor.set_selection(Selection {
            anchor: row0_first_char,
            head: sel_end,
        });
        cx.notify();
    });
    let b = boxes(&view, cx);
    assert!(end - first >= 2 && b.len() == 2, "two selected rows: {b:?}");
    let (indent_page_x, end_page_x) = view.read_with(cx, |v, _| {
        (
            v.to_page_point(v.point_of(row0_first_char).unwrap()).x,
            v.to_page_point(v.point_of(sel_end).unwrap()).x,
        )
    });
    assert!(
        (b[1][0] - indent_page_x).abs() < px(0.5),
        "row 1 selection starts at indent {indent_page_x:?}: {:?}",
        b[1]
    );
    assert!(
        (b[1][2] - end_page_x).abs() < px(0.5),
        "row 1 selection ends at head {end_page_x:?}: {:?}",
        b[1]
    );
}

#[test]
fn an_overlong_token_on_an_indented_code_line_stays_on_row_zero_and_wraps_under_its_indent() {
    let url = format!("    https://example.com/{}", "segment/".repeat(20));
    let org = format!("#+begin_src text\n{url}\n#+end_src\n\nEnd.\n");
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    put_caret(&view, cx, org.len());
    let texts = view.read_with(cx, |v, _| v.row_texts());
    let first = texts
        .iter()
        .position(|t| t.contains("https://"))
        .expect("url row");
    assert!(
        !texts[first].trim().is_empty(),
        "overlong token stays on row 0: {texts:?}"
    );
    assert!(
        texts[first + 1].contains("segment"),
        "wraps onto row 1: {texts:?}"
    );
    let (indent_x, row1_left) = view.read_with(cx, |v, _| {
        (
            v.to_page_point(v.point_of(org.find("https://").unwrap()).unwrap())
                .x,
            v.row_lefts()[first + 1],
        )
    });
    assert!(
        (row1_left - indent_x).abs() < px(0.5),
        "forced continuation row aligns under indent: {row1_left:?} vs {indent_x:?}"
    );
}
