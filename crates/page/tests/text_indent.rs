//! Indentation is layout: a block indented under a list item sits under the item's text, its common indent is not drawn as text, and tabs go to the next stop as in the source.
mod common;
use common::{app, open};
use gpui::{Entity, Pixels, VisualTestContext, px};
use note_page::TextPage;
use org_text::Selection;

const NOTE: &str = "1. Install:\n\n   #+begin_src sh\n   one two \\\n   \tthree\n   #+end_src\n\n- item\n  more\n\n  Para under the item.\n\nEnd.\n";

fn x(view: &Entity<TextPage>, cx: &mut VisualTestContext, needle: &str) -> Pixels {
    let at = NOTE.find(needle).unwrap();
    view.read_with(cx, |v, _| v.point_of(at).unwrap().x)
}

fn caret(view: &Entity<TextPage>, cx: &mut VisualTestContext, at: usize) {
    view.update(cx, |v, cx| {
        v.editor.set_selection(Selection::caret(at));
        cx.notify();
    });
    cx.run_until_parked();
}

fn near(a: Pixels, b: Pixels, what: &str) {
    assert!((a - b).abs() < px(0.5), "{what}: {a:?} and {b:?}");
}

#[test]
fn code_in_a_list_item_sits_under_its_text_without_its_common_indent() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, NOTE);
    caret(&view, cx, NOTE.len());
    let code = NOTE.find("one").unwrap();
    let shown = view.read_with(cx, |v, _| v.shown_at(code));
    assert!(
        shown.lines().all(|l| !l.starts_with(' ')),
        "no common indent drawn: {shown:?}"
    );
    near(
        x(&view, cx, "one") - x(&view, cx, "Install"),
        px(12.),
        "inside the code card",
    );
    let column = (x(&view, cx, "two") - x(&view, cx, "one")) / 4.;
    let tab = x(&view, cx, "three") - x(&view, cx, "one");
    near(tab, column * 5., "the tab goes to column 8, as written");
    let before = x(&view, cx, "one");
    caret(&view, cx, NOTE.find("   one").unwrap());
    near(
        x(&view, cx, "one"),
        before,
        "showing the indent moves no code",
    );
}

#[test]
fn an_items_continuation_and_its_paragraph_line_up_with_its_text() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, NOTE);
    caret(&view, cx, NOTE.len());
    let item = x(&view, cx, "item");
    near(x(&view, cx, "more"), item, "a continuation line");
    near(x(&view, cx, "Para"), item, "a paragraph under the item");
}

/// The column each byte of `line` starts at as written, a tab going to the next eighth.
fn columns(line: &str) -> Vec<usize> {
    let mut col = 0;
    line.chars()
        .flat_map(|c| {
            let at = col;
            col = if c == '\t' {
                (col / 8 + 1) * 8
            } else {
                col + 1
            };
            std::iter::repeat_n(at, c.len_utf8())
        })
        .collect()
}

/// How wide `text` is set in `family` at `size`, shaped by GPUI on its own.
fn width(cx: &mut VisualTestContext, text: &str, family: &'static str, size: Pixels) -> Pixels {
    cx.update(|window, _| {
        let run = gpui::TextRun {
            len: text.len(),
            font: note_page::style::face(family, gpui::FontWeight::NORMAL, false),
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let text = gpui::SharedString::from(text.to_owned());
        window
            .text_system()
            .shape_line(text, size, &[run], None)
            .width()
    })
}

#[test]
fn a_tab_goes_to_the_next_eighth_column_of_its_line_as_written() {
    let code = [
        "  a\tbb\tccc",
        "  \tlead",
        "  12345678\tnine",
        "    \tdeep",
        "  a\t\tb",
    ];
    let note = format!(
        "- item\n  #+begin_src sh\n{}\n  #+end_src\n\n- item\n  x\ty\n\nEnd.\n",
        code.join("\n")
    );
    let mut cx = app();
    let (view, cx) = open(&mut cx, &note);
    caret(&view, cx, note.len());
    let painted = |cx: &mut VisualTestContext, at: usize| {
        view.read_with(cx, |v, _| v.glyph_x(at)).expect("painted")
    };
    let size = note_page::style::code_size(note_page::style::SERIF, px(note_page::style::BODY));
    let cell = width(cx, " ", note_page::style::MONO, size);
    let start = note.find("  a\tbb").unwrap();
    let left = painted(cx, start + 2);
    for line in code {
        let from = note.find(line).unwrap();
        let cols = columns(line);
        for (k, c) in line.char_indices().filter(|(_, c)| !c.is_whitespace()) {
            let want = left + cell * (cols[k] - 2) as f32;
            near(painted(cx, from + k), want, &format!("{c:?} in {line:?}"));
        }
    }
    let x = note.find("x\ty").unwrap();
    let space = width(cx, " ", note_page::style::SERIF, px(note_page::style::BODY));
    let hidden = space * 2.;
    let tab = hidden + width(cx, "x", note_page::style::SERIF, px(note_page::style::BODY));
    let stop = space * 8. * ((tab / (space * 8.)).floor() + 1.);
    let shift = painted(cx, x + 2) - painted(cx, x);
    near(
        shift,
        stop - hidden,
        "prose under an item, after its hidden indent",
    );
}
