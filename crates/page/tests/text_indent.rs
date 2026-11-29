//! Indentation is layout: a block indented under a list item sits under
//! the item's text, its common indent is not drawn as text, and tabs go
//! to the next stop as in the source.
mod common;
use common::{app, open_text};
use gpui::{Entity, Pixels, VisualTestContext, px};
use note_page::text::TextPage;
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
    let (view, cx) = open_text(&mut cx, NOTE);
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
    let (view, cx) = open_text(&mut cx, NOTE);
    caret(&view, cx, NOTE.len());
    let item = x(&view, cx, "item");
    near(x(&view, cx, "more"), item, "a continuation line");
    near(x(&view, cx, "Para"), item, "a paragraph under the item");
}
