//! The list: selection and opening by keys and by mouse, folders, rows that change, sorting, and long lists.
use gpui::{
    AppContext, Context, Entity, InteractiveElement, IntoElement, Modifiers, MouseButton,
    ParentElement, Pixels, Point, Render, SharedString, Styled, TestAppContext, VisualTestContext,
    Window, div, hsla, point, px, size,
};
use ui_kit::{Cell, Column, Controls, ListEvent, ListState, Palette, Row, list};

fn palette() -> Palette {
    let grey = hsla(0., 0., 0.5, 1.);
    Palette {
        ink: hsla(0., 0., 0.1, 1.),
        muted: grey,
        faint: grey,
        accent: hsla(0.05, 0.6, 0.4, 1.),
        paper: hsla(0., 0., 1., 1.),
        edge: hsla(0., 0., 0.85, 1.),
        ring: hsla(0.05, 0.6, 0.4, 1.),
        on_accent: hsla(0., 0., 1., 1.),
        hover: hsla(0., 0., 0.94, 1.),
        range: grey,
        chosen: (hsla(0.05, 0.55, 0.32, 1.), hsla(0.05, 0.6, 0.93, 1.)),
        font: "Noto Sans",
    }
}

gpui::actions!(harness, [Outer]);

struct Harness {
    list: Entity<ListState>,
    events: Vec<ListEvent>,
    /// How many times a key bound around the list reached it.
    outer: usize,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Controls::clear(cx);
        div()
            .key_context("Outer")
            .on_action(cx.listener(|h, _: &Outer, _, _| h.outer += 1))
            .size_full()
            .child(
                list(&self.list, palette())
                    .with_menu()
                    .removable()
                    .movable()
                    .empty("No notes"),
            )
    }
}

fn leaf(id: &str) -> Row {
    Row {
        id: id.into(),
        cells: vec![
            format!("Note {id}").into(),
            Cell::Tags(Vec::new()),
            "today".into(),
        ],
        ..Row::default()
    }
}

fn folder(id: &str, children: Vec<Row>) -> Row {
    Row {
        children,
        ..leaf(id)
    }
}

fn open(cx: &mut TestAppContext, rows: Vec<Row>) -> (Entity<Harness>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_base::init(cx);
        ui_kit::bind_keys(cx);
        cx.bind_keys([gpui::KeyBinding::new("tab", Outer, Some("Outer"))]);
    });
    let (h, vcx) = cx.add_window_view(|window, cx| {
        let columns = vec![
            Column::fill("Title"),
            Column::fixed("Tags", 120.),
            Column::fixed("Modified", 90.).end(),
        ];
        let list = cx.new(|cx| ListState::new(columns, cx));
        cx.subscribe(&list, |h: &mut Harness, _, e: &ListEvent, _| {
            h.events.push(e.clone())
        })
        .detach();
        list.update(cx, |l, cx| {
            l.set_rows(&rows, cx);
            l.focus(window, cx);
        });
        Harness {
            list,
            events: Vec::new(),
            outer: 0,
        }
    });
    vcx.simulate_resize(size(px(500.), px(300.)));
    vcx.run_until_parked();
    (h, vcx)
}

fn selected(h: &Entity<Harness>, cx: &mut VisualTestContext) -> Option<SharedString> {
    h.read_with(cx, |h, cx| h.list.read(cx).selected(cx))
}

fn events(h: &Entity<Harness>, cx: &mut VisualTestContext) -> Vec<ListEvent> {
    h.update(cx, |h, _| std::mem::take(&mut h.events))
}

/// Whether the row or title `name` is drawn, after the whole window draws again.
fn drawn(cx: &mut VisualTestContext, name: &str) -> bool {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|_, cx| Controls::get(cx, name)).is_some()
}

fn set_rows(h: &Entity<Harness>, rows: Vec<Row>, cx: &mut VisualTestContext) {
    h.update(cx, |h, cx| h.list.update(cx, |l, cx| l.set_rows(&rows, cx)));
    cx.run_until_parked();
}

#[gpui::test]
fn the_first_row_starts_selected_and_the_arrows_and_enter_open_another(cx: &mut TestAppContext) {
    let (h, cx) = open(cx, vec![leaf("a"), leaf("b"), leaf("c")]);
    assert_eq!(selected(&h, cx).as_deref(), Some("a"));
    cx.simulate_keystrokes("down down up");
    assert_eq!(selected(&h, cx).as_deref(), Some("b"));
    cx.simulate_keystrokes("enter");
    assert_eq!(events(&h, cx), [ListEvent::Open("b".into())]);
}

#[gpui::test]
fn a_folder_opens_by_enter_or_right_and_closes_by_left(cx: &mut TestAppContext) {
    let (h, cx) = open(cx, vec![folder("f", vec![leaf("f/a")]), leaf("b")]);
    assert!(!drawn(cx, "row-f/a"));
    cx.simulate_keystrokes("enter");
    assert!(drawn(cx, "row-f/a"), "Enter opens a folder");
    assert_eq!(events(&h, cx), [], "and opens nothing else");
    cx.simulate_keystrokes("left");
    assert!(!drawn(cx, "row-f/a"));
    cx.simulate_keystrokes("right down enter");
    assert_eq!(events(&h, cx), [ListEvent::Open("f/a".into())]);
}

#[gpui::test]
fn a_double_click_opens_a_row_and_a_single_click_selects_it(cx: &mut TestAppContext) {
    let (h, cx) = open(cx, vec![leaf("a"), leaf("b")]);
    let b = cx.update(|_, cx| Controls::get(cx, "row-b")).unwrap();
    cx.simulate_click(b.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(selected(&h, cx).as_deref(), Some("b"));
    assert_eq!(events(&h, cx), []);
    cx.simulate_event(gpui::MouseDownEvent {
        position: b.center(),
        button: gpui::MouseButton::Left,
        modifiers: Modifiers::none(),
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_event(gpui::MouseUpEvent {
        position: b.center(),
        button: gpui::MouseButton::Left,
        modifiers: Modifiers::none(),
        click_count: 2,
    });
    cx.run_until_parked();
    assert_eq!(events(&h, cx), [ListEvent::Open("b".into())]);
}

#[gpui::test]
fn new_rows_keep_the_selection_and_the_open_folders_or_select_the_first(cx: &mut TestAppContext) {
    let rows = || {
        vec![
            leaf("a"),
            folder("f", vec![leaf("f/x"), leaf("f/y")]),
            leaf("c"),
        ]
    };
    let (h, cx) = open(cx, rows());
    cx.simulate_keystrokes("down right down down");
    assert_eq!(selected(&h, cx).as_deref(), Some("f/y"));
    set_rows(&h, rows().into_iter().skip(1).collect(), cx);
    assert_eq!(selected(&h, cx).as_deref(), Some("f/y"), "kept by its id");
    assert!(drawn(cx, "row-f/x"), "and the folder stays open");
    set_rows(&h, vec![leaf("c"), leaf("d")], cx);
    assert_eq!(
        selected(&h, cx).as_deref(),
        Some("c"),
        "the first, once it is gone"
    );
    set_rows(&h, Vec::new(), cx);
    assert_eq!(selected(&h, cx), None);
    assert!(!drawn(cx, "row-c"));
}

#[gpui::test]
fn a_click_on_a_column_title_asks_to_sort_by_it(cx: &mut TestAppContext) {
    let (h, cx) = open(cx, vec![leaf("a")]);
    let title = cx.update(|_, cx| Controls::get(cx, "column-1")).unwrap();
    cx.simulate_click(title.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(events(&h, cx), [ListEvent::Sort(1)]);
}

#[gpui::test]
fn a_long_list_draws_only_the_rows_in_view_and_scrolls_to_a_selected_one(cx: &mut TestAppContext) {
    let rows: Vec<Row> = (0..1000).map(|i| leaf(&i.to_string())).collect();
    let (h, cx) = open(cx, rows);
    assert!(drawn(cx, "row-0"));
    assert!(!drawn(cx, "row-999"));
    h.update(cx, |h, cx| {
        h.list.update(cx, |l, cx| l.select(&"999".into(), cx))
    });
    assert!(drawn(cx, "row-999"));
    assert!(!drawn(cx, "row-0"));
}

#[gpui::test]
fn a_tags_cell_draws_a_chip_for_each_tag(cx: &mut TestAppContext) {
    let tagged = Row {
        cells: vec![
            "Trip".into(),
            Cell::Tags(vec!["travel".into(), "outdoor".into()]),
            "today".into(),
        ],
        ..leaf("t")
    };
    let untagged = Row {
        cells: vec!["Plan".into(), Cell::Tags(Vec::new()), "".into()],
        ..leaf("p")
    };
    let (_, cx) = open(cx, vec![tagged, untagged]);
    assert!(drawn(cx, "row-t-1-tag-0"));
    assert!(drawn(cx, "row-t-1-tag-1"));
    assert!(!drawn(cx, "row-t-1-tag-2"));
    assert!(!drawn(cx, "row-p-1-tag-0"));
}

#[gpui::test]
fn new_columns_replace_the_titles_and_the_cells_drawn(cx: &mut TestAppContext) {
    let (h, cx) = open(cx, vec![leaf("a")]);
    assert!(drawn(cx, "column-2"));
    let row = Row {
        cells: vec!["Note a".into(), "today".into()],
        ..leaf("a")
    };
    h.update(cx, |h, cx| {
        h.list.update(cx, |l, cx| {
            let columns = vec![Column::fill("Title"), Column::fixed("Modified", 90.)];
            l.set_columns(columns, cx);
            l.set_rows(&[row], cx);
        })
    });
    assert!(drawn(cx, "column-1"));
    assert!(!drawn(cx, "column-2"), "the third title is gone");
}

#[gpui::test]
fn an_empty_list_keeps_the_keys_and_passes_on_those_it_does_not_take(cx: &mut TestAppContext) {
    let (h, cx) = open(cx, Vec::new());
    assert!(!drawn(cx, "row-a"));
    cx.simulate_keystrokes("tab");
    assert_eq!(
        h.read_with(cx, |h, _| h.outer),
        1,
        "a key bound around the list reaches it"
    );
    set_rows(&h, vec![leaf("a"), leaf("b")], cx);
    cx.simulate_keystrokes("down");
    assert_eq!(selected(&h, cx).as_deref(), Some("b"));
}

fn click_at(cx: &mut VisualTestContext, at: gpui::Point<gpui::Pixels>, button: gpui::MouseButton) {
    cx.simulate_event(gpui::MouseDownEvent {
        position: at,
        button,
        modifiers: Modifiers::none(),
        click_count: 1,
        first_mouse: false,
    });
    cx.simulate_event(gpui::MouseUpEvent {
        position: at,
        button,
        modifiers: Modifiers::none(),
        click_count: 1,
    });
    cx.run_until_parked();
}

#[gpui::test]
fn a_right_click_selects_a_row_and_asks_for_its_menu_there(cx: &mut TestAppContext) {
    let (h, cx) = open(cx, vec![leaf("a"), leaf("b")]);
    let b = cx.update(|_, cx| Controls::get(cx, "row-b")).unwrap();
    click_at(cx, b.center(), gpui::MouseButton::Right);
    assert_eq!(selected(&h, cx).as_deref(), Some("b"));
    assert_eq!(
        events(&h, cx),
        [ListEvent::Menu {
            id: "b".into(),
            at: b.center()
        }]
    );
}

#[gpui::test]
fn a_row_s_buttons_and_keys_ask_for_its_menu_to_remove_it_and_to_rename_it(
    cx: &mut TestAppContext,
) {
    let (h, cx) = open(cx, vec![leaf("a"), leaf("b")]);
    assert!(drawn(cx, "row-a-menu") && drawn(cx, "row-a-remove"));
    let more = cx.update(|_, cx| Controls::get(cx, "row-b-menu")).unwrap();
    click_at(cx, more.center(), gpui::MouseButton::Left);
    assert!(matches!(&events(&h, cx)[..], [ListEvent::Menu { id, .. }] if id == "b"));
    let x = cx
        .update(|_, cx| Controls::get(cx, "row-a-remove"))
        .unwrap();
    click_at(cx, x.center(), gpui::MouseButton::Left);
    assert_eq!(events(&h, cx), [ListEvent::Remove("a".into())]);
    h.update_in(cx, |h, window, cx| {
        h.list.clone().update(cx, |l, cx| l.focus(window, cx))
    });
    cx.simulate_keystrokes("delete f2 shift-f10");
    let got = events(&h, cx);
    assert_eq!(
        got[..2],
        [ListEvent::Remove("a".into()), ListEvent::Rename("a".into())]
    );
    assert!(
        matches!(&got[2..], [ListEvent::Menu { id, .. }] if id == "a"),
        "{got:?}"
    );
}

#[gpui::test]
fn a_name_typed_in_place_is_given_on_enter_and_dropped_on_escape(cx: &mut TestAppContext) {
    let (h, cx) = open(cx, vec![leaf("a"), leaf("b")]);
    let edit = |h: &Entity<Harness>, cx: &mut VisualTestContext| {
        h.update_in(cx, |h, window, cx| {
            h.list
                .update(cx, |l, cx| l.edit("a".into(), "Old", window, cx))
        });
        cx.run_until_parked();
    };
    edit(&h, cx);
    assert_eq!(
        h.read_with(cx, |h, cx| h.list.read(cx).editing())
            .as_deref(),
        Some("a")
    );
    cx.simulate_input("New");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(
        events(&h, cx),
        [ListEvent::Renamed {
            id: "a".into(),
            to: "New".into()
        }]
    );
    assert_eq!(h.read_with(cx, |h, cx| h.list.read(cx).editing()), None);
    edit(&h, cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(events(&h, cx), [], "Escape renames nothing");
    assert_eq!(h.read_with(cx, |h, cx| h.list.read(cx).editing()), None);
}

/// Whether row `name` was last drawn with the selection fill.
fn marked(cx: &mut VisualTestContext, name: &str) -> bool {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|_, cx| {
        cx.global::<Controls>()
            .marks
            .iter()
            .any(|(n, _)| n.as_ref() == name)
    })
}

#[gpui::test]
fn the_selection_shows_only_while_the_list_has_the_keys(cx: &mut TestAppContext) {
    let (h, cx) = open(cx, vec![leaf("a"), leaf("b")]);
    assert!(marked(cx, "row-a"), "focused: the selected row is marked");
    cx.update(|window, cx| {
        let elsewhere = cx.focus_handle();
        window.focus(&elsewhere, cx);
    });
    assert!(!marked(cx, "row-a"), "the keys elsewhere: no row is");
    assert_eq!(
        selected(&h, cx).as_deref(),
        Some("a"),
        "and the list still knows which"
    );
}

fn center(cx: &mut VisualTestContext, name: &str) -> Point<Pixels> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|_, cx| Controls::get(cx, name)).unwrap().center()
}

/// Press on the row `from`, move onto `to`, and let go there.
fn drag(cx: &mut VisualTestContext, from: &str, to: Point<Pixels>) {
    let at = center(cx, from);
    let none = Modifiers::none();
    cx.simulate_mouse_down(at, MouseButton::Left, none);
    cx.simulate_mouse_move(at + point(px(0.), px(6.)), MouseButton::Left, none);
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    cx.run_until_parked();
}

fn moved(id: &str, into: Option<&str>) -> ListEvent {
    ListEvent::Moved {
        id: id.into(),
        into: into.map(SharedString::from),
    }
}

#[gpui::test]
fn a_row_dragged_onto_a_folder_moves_into_it_and_onto_a_row_into_that_row_s_folder(
    cx: &mut TestAppContext,
) {
    let empty = Row {
        folder: true,
        ..leaf("e")
    };
    let (h, cx) = open(cx, vec![folder("f", vec![leaf("c")]), leaf("a"), empty]);
    cx.simulate_keystrokes("right");
    events(&h, cx);
    let to = center(cx, "row-f");
    drag(cx, "row-a", to);
    assert_eq!(events(&h, cx), [moved("a", Some("f"))]);
    let to = center(cx, "row-e");
    drag(cx, "row-a", to);
    assert_eq!(
        events(&h, cx),
        [moved("a", Some("e"))],
        "a folder with no rows in it"
    );
    let to = center(cx, "row-a");
    drag(cx, "row-c", to);
    assert_eq!(
        events(&h, cx),
        [moved("c", None)],
        "onto a top-level row: the top"
    );
    drag(cx, "row-c", point(px(250.), px(280.)));
    assert_eq!(
        events(&h, cx),
        [moved("c", None)],
        "below the rows: the top"
    );
}

#[gpui::test]
fn a_row_dropped_where_it_is_or_a_folder_dropped_inside_itself_does_not_move(
    cx: &mut TestAppContext,
) {
    let (h, cx) = open(cx, vec![folder("f", vec![leaf("c"), leaf("d")]), leaf("a")]);
    cx.simulate_keystrokes("right");
    events(&h, cx);
    for (from, to) in [
        ("row-c", "row-d"),
        ("row-f", "row-c"),
        ("row-f", "row-f"),
        ("row-a", "row-a"),
    ] {
        let at = center(cx, to);
        drag(cx, from, at);
        assert_eq!(events(&h, cx), [], "{from} onto {to}");
    }
}
