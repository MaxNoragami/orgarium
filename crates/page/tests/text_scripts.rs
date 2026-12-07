//! Rows in every script: right-to-left and mixed text wraps whole and is hit and selected where it is drawn; CJK, combining marks, emoji sequences and CRLF lines break only between graphemes.
mod common;
use common::{app, open};
use gpui::{Entity, Modifiers, MouseButton, Pixels, VisualTestContext, px};
use note_page::TextPage;
use org_text::Selection;
use unicode_segmentation::UnicodeSegmentation;

/// Rows with text, and the page x of their selection boxes when all is selected.
fn rows_and_reach(view: &Entity<TextPage>, cx: &mut VisualTestContext) -> (Vec<String>, Pixels) {
    cx.simulate_keystrokes("ctrl-a");
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let rows = v
            .row_texts()
            .into_iter()
            .filter(|r| !r.is_empty())
            .collect();
        let reach = v
            .selection_boxes()
            .iter()
            .map(|b| b[2])
            .fold(px(0.), Pixels::max);
        (rows, reach)
    })
}

/// `text` wraps onto several rows that hold all of it, none past the column.
fn wraps_whole(text: &str) -> Vec<String> {
    let mut cx = app();
    let (view, cx) = open(&mut cx, &format!("{text}\n"));
    let (rows, reach) = rows_and_reach(&view, cx);
    assert!(rows.len() >= 4, "wraps: {rows:?}");
    assert_eq!(rows.concat(), text, "every row holds its part");
    assert!(reach < px(760.), "no row runs past the column: {reach:?}");
    rows
}

#[test]
fn right_to_left_and_mixed_paragraphs_wrap_whole() {
    wraps_whole(&["שלום עולם ומה שלומך היום"; 24].join(" "));
    wraps_whole(&["مرحبا بالعالم كيف حالك"; 24].join(" "));
    wraps_whole(&["the river שלום עולם runs on and on"; 16].join(" "));
}

fn page_x(view: &Entity<TextPage>, cx: &mut VisualTestContext, at: usize) -> Pixels {
    view.read_with(cx, |v, _| {
        v.point_of(at).unwrap().x - v.row_point(0, px(0.)).unwrap().x
    })
}

#[test]
#[cfg_attr(
    windows,
    ignore = "Windows draws right-to-left text in logical order (#122)"
)]
fn a_word_in_mixed_text_is_hit_and_selected_where_it_is_drawn() {
    let org = "the river שלום עולם runs ומה שלומך on\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    for word in ["river", "שלום", "עולם", "runs", "שלומך"] {
        let a = org.find(word).unwrap();
        let b = a + word.len();
        let inside: Vec<Pixels> = (word.char_indices().skip(1))
            .map(|(i, _)| page_x(&view, cx, a + i))
            .collect();
        view.update(cx, |v, cx| {
            v.editor.set_selection(Selection { anchor: a, head: b });
            cx.notify();
        });
        cx.run_until_parked();
        let boxes = view.read_with(cx, |v, _| v.selection_boxes());
        assert_eq!(boxes.len(), 1, "{word} is one run: {boxes:?}");
        let [left, _, right, _] = boxes[0];
        for x in &inside {
            assert!(left < *x && *x < right, "{word}: {x:?} inside {boxes:?}");
        }
        let middle = view.read_with(cx, |v, _| {
            let p = v
                .point_of(a + word.char_indices().nth(1).unwrap().0)
                .unwrap();
            gpui::point(p.x - (inside[0] - (left + right) / 2.), p.y)
        });
        cx.simulate_keystrokes("ctrl-end");
        for n in 1..=2 {
            cx.simulate_event(gpui::MouseDownEvent {
                position: middle,
                button: MouseButton::Left,
                modifiers: Modifiers::none(),
                click_count: n,
                first_mouse: false,
            });
            cx.simulate_mouse_up(middle, MouseButton::Left, Modifiers::none());
        }
        let sel = view.read_with(cx, |v, _| v.editor.sel.range());
        assert_eq!(&org[sel], word, "a double click on {word}");
    }
}

/// Every row of `text` starts on a grapheme boundary of it.
fn rows_keep_graphemes(text: &str) {
    let rows = wraps_whole(text);
    let starts: Vec<usize> = text.grapheme_indices(true).map(|(i, _)| i).collect();
    let mut at = 0;
    for r in &rows {
        assert!(
            starts.contains(&at),
            "a row starts inside a grapheme at {at}: {rows:?}"
        );
        at += r.len();
    }
}

#[test]
fn cjk_combining_marks_and_emoji_sequences_break_between_graphemes() {
    rows_keep_graphemes(&"漢字かな交じり文の長い段落です。".repeat(24));
    rows_keep_graphemes(&"e\u{301}a\u{308}o\u{302}".repeat(90));
    rows_keep_graphemes(&"👩\u{200d}👩\u{200d}👧🏳\u{fe0f}\u{200d}🌈".repeat(80));
}

#[test]
fn a_crlf_line_ends_where_its_text_does() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "line one\r\nline two\r\n");
    let end = "line one".len();
    let (text_end, line_end) = (page_x(&view, cx, end), page_x(&view, cx, end + 1));
    assert_eq!(text_end, line_end, "the carriage return takes no room");
    let rows = view.read_with(cx, |v, _| v.row_texts());
    assert_eq!(rows[0], "line one\r");
}

#[test]
fn the_caret_stands_on_the_glyph_boundaries_the_row_is_drawn_with() {
    use gpui::{FontWeight, SharedString, TextRun};
    let line = "AVATAR office ffi fl To. Wave Yo, LTA";
    let mut cx = app();
    let (view, cx) = open(&mut cx, &format!("{line}\n\nEnd.\n"));
    cx.simulate_keystrokes("ctrl-end");
    cx.run_until_parked();
    let shaped = cx.update(|window, _| {
        let run = TextRun {
            len: line.len(),
            font: note_page::style::face(note_page::style::SERIF, FontWeight::NORMAL, false),
            color: note_page::style::ink(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let size = px(note_page::style::BODY);
        window
            .text_system()
            .shape_line(SharedString::from(line), size, &[run], None)
    });
    for (i, _) in line.char_indices().chain([(line.len(), ' ')]) {
        let caret = page_x(&view, cx, i);
        let drawn = shaped.x_for_index(i);
        assert!(
            (caret - drawn).abs() < px(0.01),
            "at {i}: caret {caret:?}, glyph {drawn:?}"
        );
    }
}

#[test]
#[cfg_attr(
    windows,
    ignore = "Windows draws right-to-left text in logical order (#122)"
)]
fn a_date_in_right_to_left_text_draws_its_pill_and_opens_the_picker() {
    let org = "שלום <2026-11-28 Sat> עולם\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    cx.simulate_keystrokes("ctrl-end");
    cx.run_until_parked();
    let pills = view.read_with(cx, |v, _| v.pills_drawn());
    assert_eq!(pills.len(), 1, "{pills:?}");
    assert!(
        pills[0].size.width > px(30.),
        "the pill has width: {pills:?}"
    );
    cx.simulate_click(pills[0].center(), Modifiers::none());
    cx.run_until_parked();
    assert!(
        view.read_with(cx, |v, _| v.is_picking()),
        "the picker opens"
    );
    cx.simulate_keystrokes("escape");
    assert_eq!(view.read_with(cx, |v, _| v.text().to_owned()), org);
}

#[test]
fn input_method_bounds_of_a_right_to_left_word_cover_where_it_is_drawn() {
    use gpui::EntityInputHandler;
    let org = "the river שלום עולם runs\n";
    let (a, b) = (
        org.find("שלום").unwrap(),
        org.find("שלום").unwrap() + "שלום".len(),
    );
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    view.update(cx, |v, cx| {
        v.editor.set_selection(Selection { anchor: a, head: b });
        cx.notify();
    });
    cx.run_until_parked();
    let drawn = view.read_with(cx, |v, _| v.selection_boxes()[0]);
    let left = view.read_with(cx, |v, _| v.row_point(0, drawn[0]).unwrap().x);
    let utf16 = |o: usize| org[..o].encode_utf16().count();
    let bounds = cx
        .update(|window, cx| {
            view.update(cx, |v, cx| {
                v.bounds_for_range(utf16(a)..utf16(b), Default::default(), window, cx)
            })
        })
        .unwrap();
    assert!(
        (bounds.left() - left).abs() < px(1.),
        "{bounds:?} from {left:?}"
    );
    assert!(
        (bounds.size.width - (drawn[2] - drawn[0])).abs() < px(1.),
        "{bounds:?} as wide as {drawn:?}"
    );
}
