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
    cx.update(folio_page::init);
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

fn shown(view: &Entity<PageView>, cx: &mut VisualTestContext, block: usize) -> String {
    cx.run_until_parked();
    view.read_with(cx, |v, _| v.shown_text(block))
}

#[test]
fn delimiters_show_while_the_caret_rests_in_a_mark() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "Plain *bold* text\n");
    assert_eq!(shown(&view, cx, 0), "Plain bold text");
    let p = at(&view, cx, 0, 8);
    cx.simulate_click(p, Modifiers::none());
    assert_eq!(shown(&view, cx, 0), "Plain *bold* text");
    cx.simulate_keystrokes("end");
    assert_eq!(shown(&view, cx, 0), "Plain bold text");
}

#[test]
fn typing_org_syntax_formats_live_from_keys() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "");
    keys(cx, "a *b*");
    let marks = view.read_with(cx, |v, _| v.editor.rich(0).marks.len());
    assert_eq!(marks, 1);
    // Undo takes back only the formatting.
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(
        view.read_with(cx, |v, _| v.editor.rich(0).text.clone()),
        "a *b*"
    );
    cx.simulate_keystrokes("ctrl-y");
    keys(cx, " c");
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(
        org(&view, cx),
        "a *b*\n",
        "the space and c were one typing step"
    );
}

fn notes() -> Vec<folio_page::NoteRef> {
    ["Kant's Synthesis", "Cave Allegory", "Know Thyself"]
        .iter()
        .enumerate()
        .map(|(i, t)| folio_page::NoteRef {
            title: (*t).into(),
            target: format!("id:N{i}"),
            detail: "zettel".into(),
        })
        .collect()
}

#[test]
fn double_bracket_completes_note_links() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "");
    view.update(cx, |v, cx| v.set_notes(notes(), cx));
    keys(cx, "see [[k");
    let titles = view.read_with(cx, |v, _| v.completion_titles());
    assert_eq!(titles, ["Kant's Synthesis", "Know Thyself"]);
    keys(cx, "s");
    let titles = view.read_with(cx, |v, _| v.completion_titles());
    assert_eq!(
        titles,
        ["Kant's Synthesis"],
        "initials match, loose letters don't"
    );
    cx.simulate_keystrokes("backspace");
    cx.simulate_keystrokes("down enter");
    keys(cx, " now");
    assert_eq!(org(&view, cx), "see [[id:N2][Know Thyself]] now\n");
}

#[test]
fn escape_dismisses_completion_and_keeps_the_text() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "");
    view.update(cx, |v, cx| v.set_notes(notes(), cx));
    keys(cx, "[[ca");
    cx.simulate_keystrokes("escape");
    assert!(view.read_with(cx, |v, _| v.completion_titles()).is_empty());
    // Enter now splits the paragraph instead of accepting a note.
    cx.simulate_keystrokes("enter");
    let blocks = view.read_with(cx, |v, _| v.editor.doc.blocks.len());
    assert_eq!(
        (
            blocks,
            view.read_with(cx, |v, _| v.editor.rich(0).text.clone())
        ),
        (2, "[[ca".into())
    );
}

#[test]
fn ctrl_k_links_the_selection() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "Read the manual\n");
    let from = at(&view, cx, 0, 9);
    let to = at(&view, cx, 0, 15);
    drag(cx, from, to);
    cx.simulate_keystrokes("ctrl-k");
    assert!(view.read_with(cx, |v, _| v.is_editing_link()));
    cx.simulate_input("https://orgmode.org");
    cx.simulate_keystrokes("enter");
    assert_eq!(org(&view, cx), "Read the [[https://orgmode.org][manual]]\n");
    // Focus is back on the page: typing continues the note.
    cx.simulate_keystrokes("end");
    keys(cx, ".");
    assert_eq!(
        org(&view, cx),
        "Read the [[https://orgmode.org][manual]].\n"
    );
}

#[test]
fn ctrl_enter_and_ctrl_click_follow_links() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "Go [[id:X][there]] now\n");
    let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = opened.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, e: &folio_page::PageEvent, _| {
            if let folio_page::PageEvent::Open(t) = e {
                sink.borrow_mut().push(t.clone());
            }
        })
        .detach();
    });
    let p = at(&view, cx, 0, 5);
    cx.simulate_click(p, Modifiers::none());
    cx.simulate_keystrokes("ctrl-enter");
    cx.simulate_click(p, Modifiers::control());
    assert_eq!(*opened.borrow(), ["id:X", "id:X"]);
}

#[test]
fn backspacing_into_bold_types_bold() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "");
    cx.simulate_keystrokes("ctrl-b");
    keys(cx, "bold");
    cx.simulate_keystrokes("ctrl-b");
    keys(cx, " more");
    cx.simulate_keystrokes("backspace backspace backspace backspace backspace");
    keys(cx, "er");
    assert_eq!(org(&view, cx), "*bolder*\n");
}

#[test]
fn right_arrow_steps_past_the_closing_delimiter() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "a *bold* b\n");
    let p = at(&view, cx, 0, 5);
    cx.simulate_click(p, Modifiers::none());
    cx.simulate_keystrokes("right");
    let inside = view.read_with(cx, |v, _| v.point_of(Pos::new(0, 6)).unwrap().x);
    cx.simulate_keystrokes("right");
    let outside = view.read_with(cx, |v, _| v.point_of(Pos::new(0, 6)).unwrap().x);
    assert!(outside > inside, "the caret moved past the shown `*`");
    keys(cx, "!");
    assert_eq!(org(&view, cx), "a *bold*! b\n");
}

fn chip(
    view: &Entity<PageView>,
    cx: &mut VisualTestContext,
    block: usize,
    n: usize,
) -> gpui::Point<gpui::Pixels> {
    cx.run_until_parked();
    view.read_with(cx, |v, _| v.chip_point(block, n))
        .expect("chip")
}

#[test]
fn the_todo_chip_opens_a_menu_of_states() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "* TODO Call mum :family:\n");
    let p = chip(&view, cx, 0, 0);
    cx.simulate_click(p, Modifiers::none());
    assert_eq!(view.read_with(cx, |v, _| v.popover()), "menu");
    assert_eq!(org(&view, cx), "* TODO Call mum :family:\n", "nothing yet");
    cx.simulate_keystrokes("down enter");
    let org = org(&view, cx);
    assert!(
        org.starts_with("* DONE Call mum :family:\nCLOSED: ["),
        "{org}"
    );
    // Back to none: the last choice; CLOSED goes with DONE.
    let p = chip(&view, cx, 0, 0);
    cx.simulate_click(p, Modifiers::none());
    cx.simulate_keystrokes("down enter");
    assert_eq!(self::org(&view, cx), "* Call mum :family:\n");
}

#[test]
fn alt_d_sets_a_deadline_from_the_keyboard() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "* Report\n");
    cx.simulate_keystrokes("alt-d");
    assert!(view.read_with(cx, |v, _| v.is_picking_date()));
    cx.run_until_parked();
    cx.simulate_keystrokes("right enter");
    let tomorrow = chrono::Local::now().date_naive().succ_opt().unwrap();
    assert_eq!(
        org(&view, cx),
        format!("* Report\nDEADLINE: <{}>\n", tomorrow.format("%Y-%m-%d %a"))
    );
    assert!(!view.read_with(cx, |v, _| v.is_picking_date()));
    cx.simulate_keystrokes("end");
    keys(cx, "!");
    assert!(
        org(&view, cx).starts_with("* Report!\n"),
        "focus is back in the note"
    );
}

#[test]
fn planning_chip_opens_the_picker_and_escape_closes_it() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "* Lab\nDEADLINE: <2025-05-28 Wed 23:00>\n");
    // Planning dates show on the heading's own line.
    let p = chip(&view, cx, 0, 0);
    cx.simulate_click(p, Modifiers::none());
    assert!(view.read_with(cx, |v, _| v.is_picking_date()));
    cx.simulate_keystrokes("escape");
    assert!(!view.read_with(cx, |v, _| v.is_picking_date()));
    assert_eq!(org(&view, cx), "* Lab\nDEADLINE: <2025-05-28 Wed 23:00>\n");
}

#[test]
fn drawers_fold_and_unfold() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "* H\n:PROPERTIES:\n:ID: X1\n:END:\nText\n");
    assert_eq!(shown(&view, cx, 1), "");
    let p = chip(&view, cx, 1, 0);
    cx.simulate_click(p, Modifiers::none());
    assert_eq!(shown(&view, cx, 1), ":PROPERTIES:\n:ID: X1\n:END:");
}

#[test]
fn clicking_a_date_in_text_opens_the_picker() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "Meet <2025-05-28 Wed 10:00> here\n");
    let p = at(&view, cx, 0, 6);
    cx.simulate_click(p, Modifiers::none());
    assert!(view.read_with(cx, |v, _| v.is_picking_date()));
    cx.run_until_parked();
    cx.simulate_keystrokes("right right enter");
    assert_eq!(org(&view, cx), "Meet <2025-05-30 Fri 10:00> here\n");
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
fn alt_d_in_text_puts_the_date_where_the_caret_is() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "* Report\nDue on \n");
    cx.simulate_keystrokes("down end alt-d");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    let org = org(&view, cx);
    assert!(org.starts_with("* Report\nDue on <"), "{org}");
    assert!(!org.contains("DEADLINE"), "{org}");
}
