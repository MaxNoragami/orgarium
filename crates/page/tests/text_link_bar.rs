//! The link bar under a link with the caret in it, and the link field that changes a link's target: what they show, where they sit, and their keys and buttons.
mod common;
use common::{app, events, open};
use gpui::{
    Entity, Focusable, Modifiers, MouseButton, Pixels, Point, VisualTestContext, point, px,
};
use note_page::{NoteRef, TextPage};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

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

/// The link bar's box, with the caret at `at`, after a single settle pass.
fn bar_with_caret(
    view: &Entity<TextPage>,
    cx: &mut VisualTestContext,
    at: usize,
) -> gpui::Bounds<Pixels> {
    view.update(cx, |v, cx| v.set_caret(at, cx));
    cx.run_until_parked();
    cx.update(|_, cx| ui_kit::Controls::get(cx, "link-bar"))
        .expect("the bar")
}

/// Scroll `at`'s row to `10 px` from the top and return `(bar, row, next_row)`.
fn scroll_near_top(
    org: &str,
    at: usize,
    next_at: usize,
) -> (
    gpui::Bounds<Pixels>,
    gpui::Bounds<Pixels>,
    gpui::Bounds<Pixels>,
) {
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    bar_with_caret(&view, cx, at);
    let row = view.read_with(cx, |v, _| v.grapheme_box(at).unwrap());
    let middle = point(px(450.), px(400.));
    cx.simulate_mouse_move(middle, None, Modifiers::none());
    cx.simulate_event(gpui::ScrollWheelEvent {
        position: middle,
        delta: gpui::ScrollDelta::Pixels(point(px(0.), -(row.top() - px(10.)))),
        ..Default::default()
    });
    cx.run_until_parked();
    assert!(common::control_problems(cx).is_empty());
    let bar = cx
        .update(|_, cx| ui_kit::Controls::get(cx, "link-bar"))
        .expect("the bar");
    let (row, next) = view.read_with(cx, |v, _| {
        (
            v.grapheme_box(at).unwrap(),
            v.grapheme_box(next_at).unwrap(),
        )
    });
    (bar, row, next)
}

#[test]
fn the_link_bar_places_from_the_current_frame_and_avoids_covering_the_next_row() {
    let wrapped = format!(
        "Lead.\n\n{}[[https://example.org/a][a label that wraps]] {}\n\nNext line [[id:x][another]].\n",
        "word ".repeat(30),
        "tail ".repeat(10)
    );
    let mut cx = app();
    let (view, cx) = open(&mut cx, &wrapped);
    let (start, caret) = (
        wrapped.find("[[https").unwrap(),
        wrapped.find("wraps").unwrap(),
    );
    let frames = note_page::prepaints();
    let bar = bar_with_caret(&view, cx, caret);
    assert_eq!(note_page::prepaints() - frames, 1, "placed on frame 1");
    let (first, at_caret) = view.read_with(cx, |v, _| {
        (
            v.grapheme_box(start).unwrap(),
            v.grapheme_box(caret).unwrap(),
        )
    });
    assert!(bar.bottom() <= first.top(), "above link's first row");
    assert!(
        (bar.left() - first.left()).abs() <= px(2.),
        "aligned on frame 1"
    );
    assert!(
        bar.intersect(&at_caret).size.height <= px(0.),
        "off caret's row"
    );

    let top_org = "Read [[https://example.org/a][top link]] now.\nNext row text.\n";
    let mut cx_top = app();
    let (view, cx) = open(&mut cx_top, top_org);
    let bar = bar_with_caret(&view, cx, top_org.find("top link").unwrap());
    let (first, next) = view.read_with(cx, |v, _| {
        (
            v.grapheme_box(top_org.find("[[").unwrap()).unwrap(),
            v.grapheme_box(top_org.find("Next").unwrap()).unwrap(),
        )
    });
    assert!(bar.bottom() <= first.top() && bar.intersect(&next).is_empty());
    assert!(common::control_problems(cx).is_empty());

    let near = format!(
        "{}[[https://example.org/a][near the top]] then text.\n{}",
        "Lead.\n\n".repeat(30),
        "More.\n\n".repeat(30)
    );
    let (bar, row, next) = scroll_near_top(
        &near,
        near.find("near").unwrap(),
        near.find("More.").unwrap(),
    );
    assert!(
        row.top() < px(38.) && bar.intersect(&row).is_empty() && bar.intersect(&next).is_empty()
    );

    let full = format!(
        "{}[[https://example.org/a][near]] {}\nMore.\n{}",
        "Lead.\n\n".repeat(30),
        "word ".repeat(24),
        "Tail.\n\n".repeat(30)
    );
    let (bar, row, next) = scroll_near_top(
        &full,
        full.find("near").unwrap(),
        full.find("More.").unwrap(),
    );
    assert!(bar.intersect(&row).is_empty() && bar.intersect(&next).is_empty());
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

#[test]
fn the_link_bar_is_laid_out_by_its_own_spacing_alone() {
    let org = "Read [[id:abc][the plan]] now.\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    view.update(cx, |v, cx| v.set_caret(org.find("plan").unwrap(), cx));
    cx.run_until_parked();
    let (bar, label) = cx.update(|_, cx| {
        let c = cx.try_global::<ui_kit::Controls>().unwrap();
        (c.drawn["link-bar"], c.noted["link-bar label"])
    });
    let buttons = ["link-open", "link-copy", "link-edit", "link-remove"]
        .map(|n| cx.update(|_, cx| ui_kit::Controls::get(cx, n)).expect(n));
    // The bar is recorded inside its 1 px edge.
    assert_eq!(
        label.left() - bar.left(),
        px(8.),
        "the label starts after the padding"
    );
    assert_eq!(
        buttons[0].left() - label.right(),
        px(4.),
        "one gap, then the first button"
    );
    for pair in buttons.windows(2) {
        assert_eq!(
            pair[1].left() - pair[0].right(),
            px(4.),
            "one gap between buttons"
        );
    }
    assert_eq!(
        bar.right() - buttons[3].right(),
        px(4.),
        "padding after the last"
    );
    for b in buttons {
        assert_eq!(b.size.height, px(24.));
        assert_eq!(b.top() - bar.top(), px(4.), "padding above");
    }
    assert_eq!(bar.size.height, px(32.), "nothing else takes room");
}

#[test]
fn ctrl_k_in_the_link_field_keeps_the_draft() {
    let org = "Read [[id:abc][the plan]] now.\n";
    let mut cx = app();
    let (view, cx) = field_on(&mut cx, org, "plan", vec![]);
    cx.simulate_input("id:new");
    cx.simulate_keystrokes("ctrl-k enter");
    let text = view.read_with(cx, |v, _| v.text().to_owned());
    assert_eq!(text, "Read [[id:new][the plan]] now.\n");
}

fn wait(cx: &mut VisualTestContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.run_until_parked();
}

#[test]
fn the_link_bar_caches_its_destination_across_blinks_and_refreshes_on_change() {
    let org = "Read [[id:abc][the plan]] and [[id:def][packing]] now.\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    let calls = Rc::new(Cell::new(0usize));
    let count = calls.clone();
    view.update(cx, |v, cx| {
        v.set_link_names(
            move |t| {
                count.set(count.get() + 1);
                match t {
                    "id:abc" => Some("Trip plans".to_owned()),
                    "id:def" => Some("Packing".to_owned()),
                    _ => None,
                }
            },
            cx,
        );
    });
    cx.run_until_parked();
    assert_eq!(calls.get(), 0, "no lookup outside a link");

    bar_with_caret(&view, cx, org.find("plan").unwrap());
    assert_eq!(calls.get(), 1, "one lookup on entering the link");
    for _ in 0..4 {
        wait(cx, 500);
    }
    cx.simulate_keystrokes("right left");
    cx.run_until_parked();
    assert_eq!(calls.get(), 1, "blinks and moves inside link reuse cache");

    bar_with_caret(&view, cx, org.find("packing").unwrap());
    assert_eq!(calls.get(), 2, "entering another link looks up once");
    assert_eq!(
        view.read_with(cx, |v, _| v.link_destination()).as_deref(),
        Some("Packing")
    );

    let updated = Rc::new(Cell::new(0usize));
    let u = updated.clone();
    view.update(cx, |v, cx| {
        v.set_link_names(
            move |t| {
                u.set(u.get() + 1);
                (t == "id:def").then(|| "Updated packing".to_owned())
            },
            cx,
        );
    });
    cx.run_until_parked();
    assert_eq!(updated.get(), 1, "updating names refreshes once");
    assert_eq!(
        view.read_with(cx, |v, _| v.link_destination()).as_deref(),
        Some("Updated packing")
    );
}

/// Move the pointer onto `needle` and wait `ms` ms.
fn hover_word(view: &Entity<TextPage>, cx: &mut VisualTestContext, needle: &str, ms: u64) {
    let at = view.read_with(cx, |v, _| v.text().find(needle).unwrap());
    let pt = view.read_with(cx, |v, _| v.grapheme_box(at).unwrap().center());
    cx.simulate_mouse_move(pt, None, Modifiers::none());
    wait(cx, ms);
}

#[test]
fn hovering_a_closed_link_opens_the_bar_and_keeps_focus_untouched() {
    let org = "Lead.\n\nRead [[id:abc][the plan]] and [[id:pack][packing]] now.\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    view.update(cx, |v, cx| {
        v.set_link_names(|t| (t == "id:abc").then(|| "Trip plans".to_owned()), cx);
    });
    let opened = events(&view, cx);
    cx.update(|window, cx| window.blur(cx));
    cx.run_until_parked();
    let focused = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| view.focus_handle(cx).is_focused(window))
    };

    hover_word(&view, cx, "plan", 0);
    assert!(control(cx, "link-bar").is_none(), "not open immediately");
    wait(cx, 150);
    assert!(control(cx, "link-bar").is_none(), "waits for hover delay");
    wait(cx, 150);
    assert!(control(cx, "link-bar").is_some(), "opens after delay");
    assert!(cx.update(|_, cx| ui_kit::Controls::shows(cx, "link-bar: Trip plans")));
    assert!(!focused(cx) && view.read_with(cx, |v, _| v.editor.sel.head) == 0);

    let open_btn = control(cx, "link-open").expect("Open button");
    cx.simulate_mouse_move(open_btn, None, Modifiers::none());
    wait(cx, 500);
    assert!(control(cx, "link-bar").is_some(), "stays open on the bar");
    cx.simulate_click(open_btn, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(*opened.borrow(), ["id:abc"]);
    press(cx, "link-copy");
    assert_eq!(clipboard(cx).as_deref(), Some("[[id:abc][the plan]]"));
    assert!(!focused(cx), "hover bar actions never take focus");

    cx.simulate_mouse_move(point(px(20.), px(500.)), None, Modifiers::none());
    wait(cx, 250);
    assert!(control(cx, "link-bar").is_none(), "closes on leave");
}

#[test]
fn hovering_a_closed_link_lets_change_target_and_remove_act_on_it() {
    let org = "Lead.\n\nRead [[id:abc][the plan]] and [[id:pack][packing]] now.\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    hover_word(&view, cx, "packing", 300);
    let edit_btn = control(cx, "link-edit").expect("Change target button");
    cx.simulate_mouse_move(edit_btn, None, Modifiers::none());
    cx.simulate_click(edit_btn, Modifiers::none());
    assert!(control(cx, "link-field").is_some());
    cx.simulate_input("id:new");
    cx.simulate_keystrokes("enter");
    let text = view.read_with(cx, |v, _| v.text().to_owned());
    assert!(text.contains("[[id:new][packing]]"), "{text}");

    view.update(cx, |v, cx| v.set_caret(0, cx));
    cx.run_until_parked();
    hover_word(&view, cx, "plan", 300);
    let remove_btn = control(cx, "link-remove").expect("Remove button");
    cx.simulate_mouse_move(remove_btn, None, Modifiers::none());
    cx.simulate_click(remove_btn, Modifiers::none());
    let text = view.read_with(cx, |v, _| v.text().to_owned());
    assert!(text.contains("Read the plan and"), "{text}");
    assert_eq!(view.read_with(cx, |v, _| v.editor.sel.head), 0);
    assert!(control(cx, "link-bar").is_none(), "closed after removal");
}
