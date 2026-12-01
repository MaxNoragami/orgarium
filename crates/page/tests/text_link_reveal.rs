//! Links and date pills open as their Org text while the caret is in them, on the page: the arrows, clicks, typing, the rows they keep, and the link bar.
mod common;
use common::{app, open};
use gpui::{Entity, Modifiers, MouseButton, Pixels, Point, VisualTestContext, px};
use note_page::{NoteRef, PageEvent, TextPage};
use std::{cell::RefCell, rc::Rc};

const LINK: &str = "[[https://example.org/a][the site]]";
const DATE: &str = "<2026-11-28 Sat>";

/// What the page shows of the block at `at`.
fn shown(view: &Entity<TextPage>, cx: &mut VisualTestContext, at: usize) -> String {
    cx.run_until_parked();
    view.read_with(cx, |v, _| v.shown_at(at))
}

/// The caret's offset after each press of `key`, `n` times.
fn walk(view: &Entity<TextPage>, cx: &mut VisualTestContext, key: &str, n: usize) -> Vec<usize> {
    (0..n)
        .map(|_| {
            cx.simulate_keystrokes(key);
            view.read_with(cx, |v, _| v.editor.sel.head)
        })
        .collect()
}

/// Whether the caret at `head` is in, or beside, the text `inner` at `start`.
fn touches(head: usize, start: usize, inner: &str) -> bool {
    start <= head && head <= start + inner.len()
}

#[test]
fn the_arrows_open_a_link_and_a_pill_as_they_reach_them_and_close_them_as_they_leave() {
    let org = format!("See {LINK} and {DATE} here.\n");
    let (link, date) = (org.find(LINK).unwrap(), org.find(DATE).unwrap());
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    let end = org.len() - 1;
    let right = walk(&view, cx, "right", end);
    assert_eq!(
        right,
        (1..=end).collect::<Vec<_>>(),
        "every offset, in order"
    );
    view.update(cx, |v, cx| v.set_caret(0, cx));
    for key in ["right", "left"] {
        if key == "left" {
            view.update(cx, |v, cx| v.set_caret(end, cx));
        }
        for _ in 0..end {
            cx.simulate_keystrokes(key);
            let head = view.read_with(cx, |v, _| v.editor.sel.head);
            let text = shown(&view, cx, head);
            assert_eq!(
                text.contains(LINK),
                touches(head, link, LINK),
                "{key} {head}"
            );
            assert_eq!(
                text.contains(DATE),
                touches(head, date, DATE),
                "{key} {head}"
            );
            assert!(!view.read_with(cx, |v, _| v.is_picking()), "only the text");
        }
    }
}

/// The caret at `letter.end` is drawn at an edge of the letter there or of `letter`, and `letter` selected is highlighted over exactly its box, as the row's clusters place it.
fn drawn_where_it_is(
    view: &Entity<TextPage>,
    cx: &mut VisualTestContext,
    letter: std::ops::Range<usize>,
) {
    view.update(cx, |v, cx| v.set_caret(letter.end, cx));
    cx.run_until_parked();
    let (caret, boxes) = view.read_with(cx, |v, _| {
        let near = [v.grapheme_box(letter.end), v.grapheme_box(letter.start)];
        (v.point_of(letter.end).unwrap(), near)
    });
    let on_edge = boxes.iter().flatten().any(|b| {
        let x = [b.left(), b.right()]
            .iter()
            .any(|x| (caret.x - *x).abs() < px(0.5));
        x && b.top() <= caret.y && caret.y <= b.bottom()
    });
    assert!(
        on_edge,
        "the caret at {} is drawn at {caret:?}, off {boxes:?}",
        letter.end
    );
    let sel = org_text::Selection {
        anchor: letter.start,
        head: letter.end,
    };
    view.update(cx, |v, cx| v.select(sel, cx));
    cx.run_until_parked();
    let (lit, letter_box, text) = view.read_with(cx, |v, _| {
        let b = v.grapheme_box(letter.start);
        let at = b.map(|b| (v.to_page_point(b.origin).x, b.size.width));
        let text = v.text()[letter.clone()].to_owned();
        (v.selection_boxes(), at.map(|(x, w)| (x, x + w)), text)
    });
    let Some(letter_box) = letter_box else {
        assert!(
            text.trim().is_empty(),
            "only a space that ends a row has no box: {text:?}"
        );
        return;
    };
    assert_eq!(lit.len(), 1, "one highlight for {letter:?}");
    let (l, r) = (lit[0][0], lit[0][2]);
    assert!(
        (l - letter_box.0).abs() < px(0.5) && (r - letter_box.1).abs() < px(0.5),
        "{letter:?} is lit over {l:?}..{r:?}, drawn over {letter_box:?}"
    );
}

#[test]
fn the_arrows_stop_everywhere_in_links_and_pills_on_wrapped_rows_and_in_right_to_left_text() {
    let wrapped = format!(
        "{}{LINK} {DATE} {}\n",
        "word ".repeat(28),
        "more ".repeat(20)
    );
    let rtl = format!("שלום {LINK} עולם {DATE} סוף\n");
    let bare = format!("{}[[https://example.org/a/b/c]] end\n", "x ".repeat(60));
    for org in [wrapped, rtl, bare] {
        let mut cx = app();
        let (view, cx) = open(&mut cx, &org);
        let end = org.len() - 1;
        let stops: Vec<usize> = (org[..end].char_indices())
            .map(|(i, c)| i + c.len_utf8())
            .collect();
        let n = stops.len();
        assert_eq!(walk(&view, cx, "right", n), stops, "Right in {org:?}");
        let mut prev = 0;
        for &o in &stops {
            drawn_where_it_is(&view, cx, prev..o);
            prev = o;
        }
        let mut back: Vec<usize> = stops[..n - 1].iter().rev().copied().collect();
        back.push(0);
        assert_eq!(walk(&view, cx, "left", n), back, "Left in {org:?}");
    }
}

#[test]
fn a_click_opens_a_link_where_it_lands_and_ctrl_click_follows_it() {
    let org = format!("See {LINK} and [[https://example.org/page]] here.\n");
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    let opened = events(&view, cx);
    let site = org.find("site").unwrap() + 2;
    let p = view.read_with(cx, |v, _| v.point_of(site).unwrap());
    cx.simulate_click(p, Modifiers::secondary_key());
    assert_eq!(*opened.borrow(), ["https://example.org/a"]);
    assert_eq!(
        view.read_with(cx, |v, _| v.editor.sel.head),
        0,
        "Ctrl+click leaves the caret"
    );
    cx.simulate_click(p + gpui::point(px(1.), px(0.)), Modifiers::none());
    assert_eq!(view.read_with(cx, |v, _| v.editor.sel.head), site);
    assert!(shown(&view, cx, site).contains(LINK), "the click opened it");
    assert_eq!(opened.borrow().len(), 1, "a plain click follows nothing");
    let page = org.find("page").unwrap() + 2;
    view.update(cx, |v, cx| v.set_caret(org.len() - 1, cx));
    cx.run_until_parked();
    let p = view.read_with(cx, |v, _| v.point_of(page).unwrap());
    cx.simulate_click(p + gpui::point(px(1.), px(0.)), Modifiers::none());
    let head = view.read_with(cx, |v, _| v.editor.sel.head);
    assert_eq!(
        head, page,
        "a closed link without a label opens at the letter clicked"
    );
}

#[test]
fn typing_in_an_open_links_label_or_target_keeps_it_open_with_the_caret() {
    let org = format!("See {LINK} here.\n");
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    for (needle, k, typed) in [("site", 2, "X"), ("example", 3, "Y")] {
        let text = view.read_with(cx, |v, _| v.text().to_owned());
        let at = text.find(needle).unwrap() + k;
        view.update(cx, |v, cx| v.set_caret(at, cx));
        cx.simulate_input(typed);
        let (text, head) = view.read_with(cx, |v, _| (v.text().to_owned(), v.editor.sel.head));
        assert_eq!(head, at + 1);
        let link = view
            .read_with(cx, |v, _| v.editor.link_at(head))
            .expect("a link");
        assert!(shown(&view, cx, head).contains(&text[link.range]), "open");
    }
    let text = view.read_with(cx, |v, _| v.text().to_owned());
    assert_eq!(text, "See [[https://exaYmple.org/a][the siXte]] here.\n");
    cx.simulate_keystrokes("end");
    assert!(!shown(&view, cx, 0).contains("[["), "leaving closes it");
}

/// Each block's top and height after the caret goes to `at`.
fn blocks_at(
    view: &Entity<TextPage>,
    cx: &mut VisualTestContext,
    at: usize,
) -> Vec<(Pixels, Pixels)> {
    view.update(cx, |v, cx| v.set_caret(at, cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| v.block_boxes())
}

#[test]
fn opening_a_link_or_a_pill_moves_nothing_unless_its_line_wraps_further() {
    let org = format!("* Plan\nSCHEDULED: {DATE}\nA {LINK} and {DATE}.\n\nBelow.\n");
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    let away = blocks_at(&view, cx, org.len());
    for needle in ["SCHEDULED", "site", "2026-11-28 Sat>."] {
        let at = org.find(needle).unwrap() + 1;
        assert_eq!(blocks_at(&view, cx, at), away, "the caret at {needle}");
    }
    let mut cx2 = app();
    let long = format!(
        "{}{LINK} {}\n\nBelow.\n",
        "word ".repeat(26),
        "w ".repeat(3)
    );
    let (view, cx) = open(&mut cx2, &long);
    let away = blocks_at(&view, cx, long.len());
    let open = blocks_at(&view, cx, long.find("site").unwrap());
    let grown = open[0].1 - away[0].1;
    assert!(grown > px(0.), "this line wraps further when open");
    assert_eq!(open[0].0, away[0].0);
    for (o, a) in open[1..].iter().zip(&away[1..]) {
        let moved = o.0 - a.0 - grown;
        assert!(
            moved.abs() < px(1. / 16.),
            "below moves by the growth alone"
        );
        assert_eq!(o.1, a.1);
    }
}

/// The targets the page asks to open.
fn events(view: &Entity<TextPage>, cx: &mut VisualTestContext) -> Rc<RefCell<Vec<String>>> {
    let opened = Rc::new(RefCell::new(Vec::new()));
    let sink = opened.clone();
    cx.update(|_, cx| {
        cx.subscribe(view, move |_, e: &PageEvent, _| {
            if let PageEvent::Open(t) = e {
                sink.borrow_mut().push(t.clone());
            }
        })
        .detach()
    });
    opened
}

fn control(cx: &mut VisualTestContext, name: &str) -> Option<Point<Pixels>> {
    cx.run_until_parked();
    cx.update(|_, cx| ui_kit::Controls::get(cx, name))
        .map(|b| b.center())
}

/// A click on control `name`.
fn press(cx: &mut VisualTestContext, name: &str) {
    let at = control(cx, name).unwrap_or_else(|| panic!("{name} is drawn"));
    cx.simulate_click(at, Modifiers::none());
}

fn clipboard(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()))
}

fn note(title: &str, target: &str) -> NoteRef {
    NoteRef {
        title: title.to_owned().into(),
        target: target.into(),
        detail: "".into(),
    }
}

#[test]
fn the_link_bar_names_the_note_and_its_buttons_work_by_mouse_and_by_key() {
    let org = "Read [[id:abc][the plan]] now, or [[https://www.example.org/a/]].\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    let notes = vec![note("Trip plans", "id:abc"), note("Packing", "id:pack")];
    view.update(cx, |v, cx| {
        v.set_notes(notes, cx);
        v.set_link_names(|t| (t == "id:abc").then(|| "Trip plans".to_owned()), cx);
    });
    let opened = events(&view, cx);
    let plan = org.find("plan").unwrap();
    view.update(cx, |v, cx| v.set_caret(plan, cx));
    assert!(control(cx, "link-bar").is_some());
    assert!(cx.update(|_, cx| ui_kit::Controls::shows(cx, "link-bar: Trip plans")));
    assert_eq!(
        view.read_with(cx, |v, _| v.link_destination()).as_deref(),
        Some("Trip plans")
    );

    let open = control(cx, "link-open").expect("an Open button");
    cx.simulate_mouse_down(open, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert!(control(cx, "link-bar").is_some(), "a press keeps the bar");
    assert_eq!(
        view.read_with(cx, |v, _| v.editor.sel.head),
        plan,
        "and the caret"
    );
    cx.simulate_mouse_up(open, MouseButton::Left, Modifiers::none());
    assert_eq!(*opened.borrow(), ["id:abc"]);
    cx.simulate_keystrokes("ctrl-enter");
    assert_eq!(opened.borrow().len(), 2, "Ctrl+Enter opens it too");

    press(cx, "link-copy");
    assert_eq!(clipboard(cx).as_deref(), Some("[[id:abc][the plan]]"));
    let web = org.find("example").unwrap();
    view.update(cx, |v, cx| v.set_caret(web, cx));
    assert_eq!(
        view.read_with(cx, |v, _| v.link_destination()).as_deref(),
        Some("example.org/a")
    );
    cx.simulate_keystrokes("ctrl-shift-c");
    assert_eq!(clipboard(cx).as_deref(), Some("https://www.example.org/a/"));

    view.update(cx, |v, cx| v.set_caret(plan, cx));
    press(cx, "link-edit");
    assert!(control(cx, "link-field").is_some());
    cx.simulate_input("pack");
    assert!(control(cx, "target-0").is_some(), "the note is offered");
    cx.simulate_keystrokes("enter");
    let text = view.read_with(cx, |v, _| v.text().to_owned());
    assert!(text.starts_with("Read [[id:pack][the plan]] now"), "{text}");

    let plan = text.find("plan").unwrap();
    view.update(cx, |v, cx| v.set_caret(plan, cx));
    press(cx, "link-remove");
    let text = view.read_with(cx, |v, _| v.text().to_owned());
    assert!(text.starts_with("Read the plan now"), "{text}");
    assert!(control(cx, "link-bar").is_none(), "no link, no bar");
}

#[test]
fn backspace_after_a_link_takes_its_label_a_letter_at_a_time() {
    let org = "See [[id:x][ab]] now\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    view.update(cx, |v, cx| v.set_caret(org.find(" now").unwrap(), cx));
    cx.simulate_keystrokes("backspace");
    assert_eq!(
        view.read_with(cx, |v, _| v.text().to_owned()),
        "See [[id:x][a]] now\n"
    );
    cx.simulate_keystrokes("backspace");
    assert_eq!(view.read_with(cx, |v, _| v.text().to_owned()), "See  now\n");
}

#[test]
fn a_click_on_a_date_pill_opens_the_picker_alone_and_the_arrows_open_its_text() {
    let org = format!("* Trip {DATE}\nSCHEDULED: {DATE}\nMeet {DATE} there.\n\nEnd\n");
    let starts: Vec<usize> = org.match_indices(DATE).map(|(i, _)| i).collect();
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    let end = org.len();
    for (n, &at) in starts.iter().enumerate() {
        view.update(cx, |v, cx| v.set_caret(end, cx));
        cx.run_until_parked();
        let pill = view.read_with(cx, |v, _| v.pills_drawn()[n].center());
        cx.simulate_click(pill, Modifiers::none());
        assert!(
            view.read_with(cx, |v, _| v.is_picking()),
            "pill {n} opens the picker"
        );
        let sel = view.read_with(cx, |v, _| v.editor.sel);
        assert_eq!(
            sel,
            org_text::Selection::caret(end),
            "pill {n} leaves the caret"
        );
        assert!(
            !shown(&view, cx, at).contains(DATE),
            "pill {n} stays a pill"
        );
        cx.simulate_keystrokes("escape");
        view.update(cx, |v, cx| v.set_caret(at, cx));
        cx.simulate_keystrokes("right");
        assert!(
            shown(&view, cx, at).contains(DATE),
            "the arrows open pill {n}"
        );
        assert!(!view.read_with(cx, |v, _| v.is_picking()));
        cx.simulate_keystrokes("alt-.");
        let picking = view.read_with(cx, |v, _| v.picking());
        assert_eq!(picking.as_deref(), Some(DATE), "Alt+. opens date {n}");
        cx.simulate_keystrokes("escape");
    }
}

/// A page on `org` with the notes `notes` and the link field open on the link at `needle`.
fn field_on<'a>(
    cx: &'a mut gpui::TestAppContext,
    org: &str,
    needle: &str,
    notes: Vec<NoteRef>,
) -> (Entity<TextPage>, &'a mut VisualTestContext) {
    let (view, cx) = open(cx, org);
    view.update(cx, |v, cx| v.set_notes(notes, cx));
    view.update(cx, |v, cx| v.set_caret(org.find(needle).unwrap(), cx));
    cx.simulate_keystrokes("ctrl-k");
    cx.run_until_parked();
    (view, cx)
}

#[test]
fn the_field_finds_notes_in_the_list_as_it_is_when_notes_change_under_it() {
    let org = "Read [[id:abc][the plan]] now.\n";
    let mut cx = app();
    let notes = vec![note("Trip plans", "id:abc"), note("Packing", "id:pack")];
    let (view, cx) = field_on(&mut cx, org, "plan", notes);
    cx.simulate_input("pack");
    view.update(cx, |v, cx| {
        v.set_notes(vec![note("Packing list", "id:pack2")], cx)
    });
    cx.simulate_keystrokes("enter");
    let text = view.read_with(cx, |v, _| v.text().to_owned());
    assert_eq!(text, "Read [[id:pack2][the plan]] now.\n");
}

#[test]
fn page_keys_leave_the_text_alone_while_the_field_is_open_and_the_field_writes_only_where_it_opened()
 {
    let org = "Read [[id:abc][the plan]] now.\n";
    let mut cx = app();
    let (view, cx) = field_on(&mut cx, org, "plan", vec![]);
    cx.simulate_input("id:new");
    cx.simulate_keystrokes("ctrl-shift-k ctrl-b");
    assert_eq!(
        view.read_with(cx, |v, _| v.text().to_owned()),
        org,
        "no edit behind the field"
    );
    view.update(cx, |v, _| {
        v.editor.set_selection(org_text::Selection::caret(0));
        v.editor.type_text("Do ");
    });
    cx.simulate_keystrokes("enter");
    let text = view.read_with(cx, |v, _| v.text().to_owned());
    assert_eq!(
        text,
        format!("Do {org}"),
        "the text under the field changed, so Enter writes nothing"
    );
    assert!(control(cx, "link-field").is_none(), "and closes the field");
}

#[test]
fn a_drag_that_opens_a_link_keeps_its_end_under_the_pointer() {
    let org = "Go [[https://example.org/a/very/long/path/that/goes/on/and/on][here]] then on to the end of the line.\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    let from = view.read_with(cx, |v, _| v.point_of(1).unwrap());
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    let then = org.find("then").unwrap() + 2;
    let p = view.read_with(cx, |v, _| v.point_of(then).unwrap());
    cx.simulate_mouse_move(p, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    let (head, at) = view.read_with(cx, |v, _| {
        let head = v.editor.sel.head;
        (head, v.point_of(head).unwrap())
    });
    assert!(
        shown(&view, cx, 0).contains("[[https"),
        "the drag opened the link"
    );
    assert!(
        (at.x - p.x).abs() < px(12.) && (at.y - p.y).abs() < px(10.),
        "the end, {head}, is drawn at {at:?}, under the pointer at {p:?}"
    );
    cx.simulate_mouse_up(p, MouseButton::Left, Modifiers::none());
}

#[test]
fn a_selection_from_inside_a_closed_links_brackets_is_highlighted_from_its_end() {
    let org = "a [[https://x.org/p]] b c d\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    let inside = org.find("]] b").unwrap() + 1;
    view.update(cx, |v, cx| v.set_caret(inside, cx));
    cx.simulate_keystrokes("shift-right shift-right shift-right shift-right");
    cx.run_until_parked();
    let (sel, boxes, pill) = view.read_with(cx, |v, _| {
        let pill = v.to_page_point(v.pills_drawn()[0].origin).x + v.pills_drawn()[0].size.width;
        (v.editor.sel.range(), v.selection_boxes(), pill)
    });
    assert!(!shown(&view, cx, 0).contains("[["), "the link closed");
    assert_eq!(boxes.len(), 1);
    assert!(
        (boxes[0][0] - pill).abs() < px(1.),
        "from the pill's end: {boxes:?} {pill:?}"
    );
    cx.simulate_keystrokes("backspace");
    let mut want = org.to_owned();
    want.replace_range(sel, "");
    assert_eq!(
        view.read_with(cx, |v, _| v.text().to_owned()),
        want,
        "what was selected goes"
    );
}

#[test]
fn alt_period_on_or_beside_any_date_opens_that_date_and_done_writes_it_in_place() {
    let org = format!("* Trip\nSCHEDULED: {DATE}\nMeet {DATE} there.\n");
    let next = "<2026-11-29 Sun>";
    let starts: Vec<usize> = org.match_indices(DATE).map(|(i, _)| i).collect();
    for (n, &start) in starts.iter().enumerate() {
        for at in [start, start + 5, start + DATE.len()] {
            let mut cx = app();
            let (view, cx) = open(&mut cx, &org);
            view.update(cx, |v, cx| v.set_caret(at, cx));
            cx.run_until_parked();
            cx.simulate_keystrokes("alt-.");
            let picking = view.read_with(cx, |v, _| v.picking());
            assert_eq!(picking.as_deref(), Some(DATE), "date {n} from {at}");
            cx.simulate_keystrokes("right enter");
            let mut want = org.clone();
            want.replace_range(start..start + DATE.len(), next);
            assert_eq!(
                view.read_with(cx, |v, _| v.text().to_owned()),
                want,
                "date {n} from {at}"
            );
        }
    }
}

#[test]
fn a_link_whose_target_runs_over_lines_opens_on_its_own_rows() {
    for org in [
        "See [[https://a\n  b][the site]] here.\n\nBelow.\n",
        "See [[https://a \n\tb]] here.\n\nBelow.\n",
    ] {
        let mut cx = app();
        let (view, cx) = open(&mut cx, org);
        let away = blocks_at(&view, cx, org.len());
        let open = blocks_at(&view, cx, org.find("://").unwrap());
        assert_eq!(open, away, "nothing moves in {org:?}");
        let text = shown(&view, cx, 0);
        assert!(
            text.contains("[[https://a b]"),
            "the line break shows as a space: {text:?}"
        );
    }
}

/// How many blocks laying the page out again looks at after `key` with the caret at `at`.
fn work_after(view: &Entity<TextPage>, cx: &mut VisualTestContext, at: usize, key: &str) -> usize {
    view.update(cx, |v, cx| v.set_caret(at, cx));
    cx.run_until_parked();
    let before = note_page::block_work();
    cx.simulate_keystrokes(key);
    cx.run_until_parked();
    note_page::block_work() - before
}

#[test]
fn opening_a_link_near_the_top_of_a_long_note_lays_out_only_its_block() {
    for n in [250, 5000] {
        let org = format!("See {LINK} here.\n\n{}", "A line of text.\n\n".repeat(n));
        let mut cx = app();
        let (view, cx) = open(&mut cx, &org);
        let before_link = org.find(LINK).unwrap() - 1;
        let into = work_after(&view, cx, before_link, "right");
        let out = work_after(&view, cx, before_link + 1, "left left");
        assert!(
            into <= 4 && out <= 4,
            "{n} paragraphs: {into} and {out} blocks"
        );
    }
}

/// The link bar's box, with the caret at `at`.
fn bar_with_caret(
    view: &Entity<TextPage>,
    cx: &mut VisualTestContext,
    at: usize,
) -> gpui::Bounds<Pixels> {
    view.update(cx, |v, cx| v.set_caret(at, cx));
    cx.run_until_parked();
    cx.run_until_parked();
    cx.update(|_, cx| ui_kit::Controls::get(cx, "link-bar"))
        .expect("the bar")
}

#[test]
fn the_link_bar_sits_above_the_links_row_and_below_it_only_without_room() {
    let wrapped = format!(
        "Lead.\n\n{}[[https://example.org/a][a label that wraps]] {}\n\nNext line [[id:x][another]].\n",
        "word ".repeat(30),
        "tail ".repeat(10)
    );
    let mut cx = app();
    let (view, cx) = open(&mut cx, &wrapped);
    let start = wrapped.find("[[https").unwrap();
    let caret = wrapped.find("wraps").unwrap();
    let bar = bar_with_caret(&view, cx, caret);
    let boxes = view.read_with(cx, |v, _| {
        (
            v.grapheme_box(start).unwrap(),
            v.grapheme_box(caret).unwrap(),
        )
    });
    assert!(
        bar.bottom() <= boxes.0.top(),
        "above the link's first row: {bar:?} {boxes:?}"
    );
    assert!(
        bar.intersect(&boxes.1).size.height <= px(0.),
        "off the caret's row"
    );

    let org = format!(
        "{}[[https://example.org/a][near the top]] then text.\n{}",
        "Lead.\n\n".repeat(30),
        "More.\n\n".repeat(30)
    );
    let mut cx2 = app();
    let (view, cx) = open(&mut cx2, &org);
    let at = org.find("near").unwrap();
    bar_with_caret(&view, cx, at);
    let row = view.read_with(cx, |v, _| v.grapheme_box(at).unwrap());
    let middle = gpui::point(px(450.), px(400.));
    cx.simulate_mouse_move(middle, None, Modifiers::none());
    cx.simulate_event(gpui::ScrollWheelEvent {
        position: middle,
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), -(row.top() - px(10.)))),
        ..Default::default()
    });
    cx.run_until_parked();
    let bar = cx
        .update(|_, cx| ui_kit::Controls::get(cx, "link-bar"))
        .expect("the bar");
    let row = view.read_with(cx, |v, _| v.grapheme_box(at).unwrap());
    assert!(row.top() < px(44.), "the row is near the top: {row:?}");
    assert!(
        bar.top() >= row.bottom() - px(4.),
        "below when there is no room above: {bar:?} {row:?}"
    );
}

#[test]
fn ctrl_enter_in_the_link_field_follows_nothing() {
    let org = "Read [[id:abc][the plan]] now.\n";
    let mut cx = app();
    let (view, cx) = field_on(&mut cx, org, "plan", vec![]);
    let opened = events(&view, cx);
    cx.simulate_input("id:new");
    cx.simulate_keystrokes("ctrl-enter");
    assert!(opened.borrow().is_empty(), "no link followed");
    assert!(control(cx, "link-field").is_some(), "the field stays open");
    assert_eq!(
        view.read_with(cx, |v, _| v.text().to_owned()),
        org,
        "the note is unchanged"
    );
}
