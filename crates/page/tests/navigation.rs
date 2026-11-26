//! Moving the caret with the arrows across kinds of block.
use folio_page::PageView;
use gpui::{Entity, Focusable, TestAppContext, TestDispatcher, VisualTestContext, px, size};

fn app() -> TestAppContext {
    let text = gpui_platform::current_platform(true).text_system();
    TestAppContext::build_with_text_system(TestDispatcher::new(7), None, text)
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    org: &str,
) -> (Entity<PageView>, &'a mut VisualTestContext) {
    cx.update(folio_page::init);
    let doc = folio_org::parse(org);
    let (view, vcx) = cx.add_window_view(|_, cx| PageView::new(doc, cx));
    vcx.simulate_resize(size(px(900.), px(700.)));
    vcx.update(|window, cx| window.focus(&view.focus_handle(cx), cx));
    vcx.run_until_parked();
    (view, vcx)
}

#[test]
fn down_from_a_heading_passes_its_chip_row() {
    let mut cx = app();
    let (view, cx) = open(
        &mut cx,
        "* TODO Report on the river expedition :work:travel:\nDEADLINE: <2026-11-28 Sat 10:00 +1w>\n* Lab\n",
    );
    cx.simulate_keystrokes("end down");
    let head = view.read_with(cx, |v, _| v.editor.sel.head);
    assert_eq!(head.block, 2, "on the next heading");
    cx.simulate_keystrokes("up");
    let head = view.read_with(cx, |v, _| v.editor.sel.head);
    assert_eq!(head.block, 0, "back on the first");
}

#[test]
fn arrows_go_through_code_blocks() {
    let mut cx = app();
    let (view, cx) = open(
        &mut cx,
        "Text above\n#+begin_src python :session\nx = 1\ny = 2\n#+end_src\nText below\n",
    );
    cx.simulate_keystrokes("down");
    assert_eq!(
        view.read_with(cx, |v, _| v.editor.sel.head.block),
        1,
        "into the code"
    );
    cx.simulate_keystrokes("down down");
    assert_eq!(
        view.read_with(cx, |v, _| v.editor.sel.head.block),
        2,
        "out below"
    );
    cx.simulate_keystrokes("up up up");
    assert_eq!(
        view.read_with(cx, |v, _| v.editor.sel.head.block),
        0,
        "back above"
    );
}

#[test]
fn up_from_code_after_a_long_line_leaves_the_block() {
    // The goal column comes from a long line below; the code's label row
    // must not catch the caret.
    let mut cx = app();
    let long = "word ".repeat(60);
    let (view, cx) = open(
        &mut cx,
        &format!("Above\n#+begin_src python\nf(x)\n#+end_src\n{long}\n"),
    );
    let block =
        |cx: &mut gpui::VisualTestContext| view.read_with(cx, |v, _| v.editor.sel.head.block);
    cx.simulate_keystrokes("ctrl-end");
    let mut seen = vec![block(cx)];
    for _ in 0..12 {
        cx.simulate_keystrokes("up");
        seen.push(block(cx));
    }
    seen.dedup();
    assert_eq!(seen, [2, 1, 0], "up through the code, once");
}

#[test]
fn clicking_a_code_blocks_language_opens_its_line() {
    let mut cx = app();
    let (view, cx) = open(
        &mut cx,
        "Before\n#+begin_src python\nx = 1\n#+end_src\nAfter\n",
    );
    cx.run_until_parked();
    let p = view
        .read_with(cx, |v, _| {
            let n = v.chip_kinds(1).iter().position(|k| k == "lang")?;
            v.chip_point(1, n)
        })
        .expect("language chip");
    cx.simulate_click(p, gpui::Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |v, _| v.shown_text(1)),
        "#+begin_src python\nx = 1"
    );
    cx.simulate_keystrokes("backspace backspace backspace backspace backspace backspace");
    cx.simulate_input("rust");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        view.read_with(cx, |v, _| v.editor.org()),
        "Before\n#+begin_src rust\nx = 1\n#+end_src\nAfter\n"
    );
    assert_eq!(
        view.read_with(cx, |v, _| v.shown_text(1)),
        "x = 1",
        "label again"
    );
}
