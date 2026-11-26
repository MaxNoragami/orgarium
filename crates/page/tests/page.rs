//! The page driven through GPUI with simulated keyboard and mouse, using
//! the platform's real text shaping for hit testing and wrapping.
use folio_edit::Pos;
use folio_page::PageView;
use gpui::{
    Entity, Focusable, Modifiers, MouseButton, MouseDownEvent, TestAppContext, TestDispatcher,
    VisualTestContext, point, px, size,
};

fn app() -> TestAppContext {
    let text = gpui_platform::current_platform(true).text_system();
    TestAppContext::build_with_text_system(TestDispatcher::new(7), None, text)
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    org: &str,
) -> (Entity<PageView>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        folio_page::bind_keys(cx);
        folio_page::load_fonts(cx);
    });
    let doc = folio_org::parse(org);
    let (view, vcx) = cx.add_window_view(|_, cx| PageView::new(doc, cx));
    vcx.simulate_resize(size(px(900.), px(700.)));
    vcx.update(|window, cx| window.focus(&view.focus_handle(cx), cx));
    vcx.run_until_parked();
    (view, vcx)
}

fn at(
    view: &Entity<PageView>,
    cx: &mut VisualTestContext,
    block: usize,
    offset: usize,
) -> gpui::Point<gpui::Pixels> {
    cx.run_until_parked();
    view.read_with(cx, |v, _| v.point_of(Pos::new(block, offset)))
        .expect("laid out")
}

fn org(view: &Entity<PageView>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |v, _| v.editor.org())
}

fn drag(
    cx: &mut VisualTestContext,
    from: gpui::Point<gpui::Pixels>,
    to: gpui::Point<gpui::Pixels>,
) {
    let none = Modifiers::none();
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    cx.simulate_mouse_up(to, MouseButton::Left, none);
}

#[test]
fn typing_and_shortcuts_write_org() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "");
    cx.simulate_input("* Plan");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("Buy ");
    cx.simulate_keystrokes("ctrl-b");
    cx.simulate_input("red");
    cx.simulate_keystrokes("ctrl-b");
    cx.simulate_input(" ink");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("- one");
    cx.simulate_keystrokes("enter tab");
    cx.simulate_input("two");
    assert_eq!(org(&view, cx), "* Plan\nBuy *red* ink\n\n- one\n  - two\n");
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(org(&view, cx), "* Plan\nBuy *red* ink\n\n- one\n  - \n");
}

#[test]
fn clicking_and_dragging_select_the_text_under_the_mouse() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "First paragraph here.\n\nSecond *bold* line.\n");
    // Click inside "paragraph", then drag into "Second".
    let from = at(&view, cx, 0, 6);
    let to = at(&view, cx, 1, 3);
    drag(cx, from, to);
    let sel = view.read_with(cx, |v, _| v.editor.sel);
    assert_eq!((sel.anchor, sel.head), (Pos::new(0, 6), Pos::new(1, 3)));
    cx.simulate_input("X");
    assert_eq!(org(&view, cx), "First Xond *bold* line.\n");
}

#[test]
fn double_click_selects_a_word() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "alpha beta gamma\n");
    let p = at(&view, cx, 0, 8);
    cx.simulate_event(MouseDownEvent {
        position: p,
        modifiers: Modifiers::none(),
        button: MouseButton::Left,
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_input("delta");
    assert_eq!(org(&view, cx), "alpha delta gamma\n");
}

#[test]
fn up_and_down_keep_the_column_across_wrapped_lines_and_blocks() {
    let long = "word ".repeat(60);
    let src = format!("{long}\n\nshort\n");
    let mut cx = app();
    let (view, cx) = open(&mut cx, &src);
    let start = at(&view, cx, 0, 12);
    cx.simulate_click(start, Modifiers::none());
    cx.simulate_keystrokes("down");
    let (head, x) = view.read_with(cx, |v, _| {
        let h = v.editor.sel.head;
        (h, v.point_of(h).unwrap().x)
    });
    assert_eq!(head.block, 0);
    assert!(head.offset > 40, "moved to the next visual row: {head:?}");
    assert!((x - start.x).abs() < px(12.), "kept the column");
    cx.simulate_keystrokes("ctrl-end up");
    let head = view.read_with(cx, |v, _| v.editor.sel.head);
    assert_eq!(
        head.block, 0,
        "up from the last block lands in the wrapped paragraph"
    );
}

#[test]
fn checkbox_glyph_toggles() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "- [ ] task\n");
    let p = at(&view, cx, 0, 0);
    cx.simulate_click(point(p.x - px(16.), p.y), Modifiers::none());
    assert_eq!(org(&view, cx), "- [X] task\n");
}

#[test]
fn replacing_letters_inside_bold_keeps_it_bold() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "Ask it *backwards* now.\n");
    // Drag over "ckw" in the middle of the bold word.
    let from = at(&view, cx, 0, 9);
    let to = at(&view, cx, 0, 12);
    drag(cx, from, to);
    cx.simulate_input("XYZ");
    assert_eq!(org(&view, cx), "Ask it *baXYZards* now.\n");
}

#[test]
fn bold_and_italic_resolve_to_their_own_faces() {
    let mut cx = app();
    let (_, cx) = open(&mut cx, "x\n");
    let ids = cx.update(|window, _| {
        let ts = window.text_system();
        let face = |weight, style| {
            ts.resolve_font(&gpui::Font {
                weight,
                style,
                ..gpui::font(folio_page::style::SERIF)
            })
        };
        [
            face(gpui::FontWeight::NORMAL, gpui::FontStyle::Normal),
            face(gpui::FontWeight::BOLD, gpui::FontStyle::Normal),
            face(gpui::FontWeight::NORMAL, gpui::FontStyle::Italic),
            face(gpui::FontWeight::BOLD, gpui::FontStyle::Italic),
        ]
    });
    for (i, a) in ids.iter().enumerate() {
        for b in &ids[i + 1..] {
            assert_ne!(a, b, "two styles share one face: {ids:?}");
        }
    }
}

/// Type text one key at a time, the way a keyboard delivers it.
fn keys(cx: &mut VisualTestContext, text: &str) {
    for c in text.chars() {
        match c {
            ' ' => cx.simulate_keystrokes("space"),
            c => cx.simulate_input(&c.to_string()),
        }
    }
}

#[test]
fn typed_list_shortcuts_one_key_at_a_time() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "");
    keys(cx, "- milk");
    cx.simulate_keystrokes("enter");
    keys(cx, "[ ] eggs");
    assert_eq!(org(&view, cx), "- milk\n- [ ] eggs\n");
}
