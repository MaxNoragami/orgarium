//! Rows in columns, with folders that open, on GPUI Kit's headless tree. Enter or a double click opens a row.
use crate::{Button, Icon, Palette, Probed, look};
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, ScrollStrategy, SharedString, StatefulInteractiveElement, StyleRefinement, Styled,
    Subscription, Window, actions, div, prelude::FluentBuilder, px,
};
use gpui_base::actions::Confirm;
use gpui_base::{Scrollbar, Tree, TreeEntry, TreeEvent, TreeItem, TreeState};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

actions!(kit_list, [Open]);

/// Key context of a focused list, which GPUI Kit's tree names.
pub const LIST: &str = gpui_base::tree_key_context();

/// The height of a row and of the column titles.
pub const ROW: f32 = 28.;
/// How far each level of folders sits in.
const INDENT: f32 = 16.;
/// The width of a folder's arrow, kept free on every row so the titles line up.
const ARROW: f32 = 16.;
const GAP: f32 = 12.;
/// The hover group of a row, which its chips follow.
const ROW_GROUP: &str = "kit-list-row";
/// The height of a tag's chip, as the editor draws one.
const CHIP: f32 = 20.;
/// A column title's padding, which its cell gives back, so the title lines up with the text under it.
const TITLE_PAD: f32 = 4.;

/// A column: its title, its width or none to take what the others leave, and whether its text ends on the right.
#[derive(Clone, Debug)]
pub struct Column {
    pub title: SharedString,
    pub width: Option<f32>,
    pub end: bool,
}

impl Column {
    /// A column that takes the width the fixed ones leave.
    pub fn fill(title: impl Into<SharedString>) -> Self {
        Column {
            title: title.into(),
            width: None,
            end: false,
        }
    }

    /// A column `width` px wide.
    pub fn fixed(title: impl Into<SharedString>, width: f32) -> Self {
        Column {
            width: Some(width),
            ..Column::fill(title)
        }
    }

    /// Its text ends on the right, as numbers and dates do.
    pub fn end(self) -> Self {
        Column { end: true, ..self }
    }
}

/// What a row shows in one column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cell {
    Text(SharedString),
    /// Tags, each a chip as the editor draws a tag.
    Tags(Vec<SharedString>),
}

impl Cell {
    /// The words the cell shows, for a screen reader and a tree's label.
    fn text(&self) -> SharedString {
        match self {
            Cell::Text(t) => t.clone(),
            Cell::Tags(tags) => tags.join(" ").into(),
        }
    }
}

impl<T: Into<SharedString>> From<T> for Cell {
    fn from(text: T) -> Self {
        Cell::Text(text.into())
    }
}

/// A row: its id, one cell for each column, and the rows inside it, which make it a folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub id: SharedString,
    pub cells: Vec<Cell>,
    pub children: Vec<Row>,
}

/// What the person asks of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListEvent {
    /// Open the row with this id: by Enter, or by a double click.
    Open(SharedString),
    /// Sort by the column at this index, by a click on its title.
    Sort(usize),
}

/// A list's rows, its selection, and its open folders, which last while the rows change.
pub struct ListState {
    tree: Entity<TreeState>,
    columns: Rc<Vec<Column>>,
    cells: Rc<RefCell<HashMap<SharedString, Vec<Cell>>>>,
    expanded: HashSet<SharedString>,
    sort: Option<(usize, bool)>,
    _expansion: Subscription,
}

impl EventEmitter<ListEvent> for ListState {}

impl ListState {
    pub fn new(columns: Vec<Column>, cx: &mut Context<Self>) -> Self {
        let tree = cx.new(|cx| TreeState::new(cx));
        let _expansion = cx.subscribe(&tree, |list, _, event: &TreeEvent, _| match event {
            TreeEvent::Expanded(id) => _ = list.expanded.insert(id.clone()),
            TreeEvent::Collapsed(id) => _ = list.expanded.remove(id),
        });
        ListState {
            tree,
            columns: Rc::new(columns),
            cells: Rc::default(),
            expanded: HashSet::new(),
            sort: None,
            _expansion,
        }
    }

    /// Show `rows`, keeping the selected row and the open folders still among them. With none selected, the first.
    pub fn set_rows(&mut self, rows: &[Row], cx: &mut Context<Self>) {
        let selected = self.selected(cx);
        let mut cells = HashMap::new();
        let items: Vec<TreeItem> = rows.iter().map(|r| self.item(r, &mut cells)).collect();
        *self.cells.borrow_mut() = cells;
        self.tree.update(cx, |tree, cx| {
            tree.set_items(items, cx);
            if let Some(id) = selected {
                tree.set_selected_item(Some(&TreeItem::new(id, "")), cx);
            }
            if tree.selected_index().is_none() && tree.entry(0).is_some() {
                tree.set_selected_index(Some(0), cx);
            }
            if let Some(ix) = tree.selected_index() {
                tree.scroll_to_item(ix, ScrollStrategy::Nearest);
            }
        });
        cx.notify();
    }

    fn item(&self, row: &Row, cells: &mut HashMap<SharedString, Vec<Cell>>) -> TreeItem {
        cells.insert(row.id.clone(), row.cells.clone());
        let label = row.cells.first().map(Cell::text).unwrap_or_default();
        let children: Vec<TreeItem> = row.children.iter().map(|c| self.item(c, cells)).collect();
        TreeItem::new(row.id.clone(), label)
            .expanded(self.expanded.contains(&row.id))
            .children(children)
    }

    /// The selected row's id.
    pub fn selected(&self, cx: &App) -> Option<SharedString> {
        self.tree.read(cx).selected_item().map(|i| i.id.clone())
    }

    /// Select the row `id`, opening the folders around it and scrolling it into view.
    pub fn select(&mut self, id: &SharedString, cx: &mut Context<Self>) {
        self.tree.update(cx, |tree, cx| {
            tree.set_selected_item(Some(&TreeItem::new(id.clone(), "")), cx);
            tree.reveal_item(id, ScrollStrategy::Nearest, cx);
        });
    }

    /// Show `columns` from now on, such as fewer when the rows are grouped. Rows then give a cell for each.
    pub fn set_columns(&mut self, columns: Vec<Column>, cx: &mut Context<Self>) {
        self.columns = Rc::new(columns);
        cx.notify();
    }

    /// Show the rows sorted by the column at `column`, last first when `descending`, as its title's arrow.
    pub fn sorted(&mut self, column: usize, descending: bool, cx: &mut Context<Self>) {
        self.sort = Some((column, descending));
        cx.notify();
    }

    /// Give the list the keys.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.tree.update(cx, |tree, cx| tree.focus(window, cx));
    }

    /// Enter: a folder opens or closes, and any other row is opened.
    fn open_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.tree.read(cx).selected_entry() else {
            return;
        };
        if entry.is_folder() {
            window.dispatch_action(Box::new(Confirm { secondary: false }), cx);
        } else {
            cx.emit(ListEvent::Open(entry.item().id.clone()));
        }
    }
}

/// The list `state` draws, in the colours of `p`.
#[derive(IntoElement)]
pub struct List {
    state: Entity<ListState>,
    p: Palette,
    empty: SharedString,
    name: SharedString,
}

/// Draw `state` in `p`.
pub fn list(state: &Entity<ListState>, p: Palette) -> List {
    List {
        state: state.clone(),
        p,
        empty: SharedString::default(),
        name: SharedString::default(),
    }
}

impl List {
    /// A name for the list's titles and rows, such as `recent-column-0`, where a window draws more than one list.
    pub fn named(mut self, name: impl Into<SharedString>) -> Self {
        self.name = name.into();
        self
    }

    /// What the list says when it has no rows.
    pub fn empty(mut self, text: impl Into<SharedString>) -> Self {
        self.empty = text.into();
        self
    }
}

impl RenderOnce for List {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = self.p;
        let s = self.state.read(cx);
        let (tree, columns, cells, sort) =
            (s.tree.clone(), s.columns.clone(), s.cells.clone(), s.sort);
        let has_rows = tree.read(cx).entry(0).is_some();
        let scroll = tree.read(cx).scroll_handle().clone();
        let name = self.name.clone();
        let header = header(&self.state, &columns, sort, p, &name);
        let weak = self.state.downgrade();
        let rows = Tree::new(&tree)
            .size_full()
            .list_style(StyleRefinement::default().size_full())
            .item(move |_, entry, state, _, _| {
                let cells = cells
                    .borrow()
                    .get(&entry.item().id)
                    .cloned()
                    .unwrap_or_default();
                let weak = weak.clone();
                let open = move |id: SharedString, cx: &mut App| {
                    _ = weak.update(cx, |_, cx| cx.emit(ListEvent::Open(id)));
                };
                let selected = state.is_selected();
                row(entry, selected, &columns, &cells, open, &p, &name).into_any_element()
            });
        // An empty list still draws its tree, under the words, so it keeps the keys.
        let empty = (!has_rows).then(|| {
            div()
                .absolute()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(p.muted)
                .child(self.empty)
        });
        let body = div()
            .flex_1()
            .min_h_0()
            .relative()
            .child(rows)
            .children(has_rows.then(|| Scrollbar::vertical(&scroll)))
            .children(empty);
        div()
            .size_full()
            .flex()
            .flex_col()
            .font_family(p.font)
            .text_size(px(13.))
            .text_color(p.ink)
            .on_action(
                window.listener_for(&self.state, |s, _: &Open, w, cx| s.open_selected(w, cx)),
            )
            .child(header)
            .child(body)
    }
}

/// The column titles: each a button that asks to sort by its column, the sorted one with its arrow.
fn header(
    state: &Entity<ListState>,
    columns: &[Column],
    sort: Option<(usize, bool)>,
    p: Palette,
    name: &str,
) -> impl IntoElement + use<> {
    let titles = columns.iter().enumerate().map(|(i, c)| {
        let arrow = match sort {
            Some((at, true)) if at == i => Some(Icon::ChevronDown),
            Some((at, false)) if at == i => Some(Icon::ChevronUp),
            _ => None,
        };
        let weak = state.downgrade();
        let title = Button::new(named(name, format!("column-{i}")), c.title.clone(), p)
            .when_some(arrow, Button::end_icon)
            .about(format!("Sort by {}", c.title))
            .tab_stop(false)
            .px(px(TITLE_PAD))
            .on_click(move |_, _, cx| _ = weak.update(cx, |_, cx| cx.emit(ListEvent::Sort(i))));
        sized(div(), c, 2. * TITLE_PAD)
            .mx(px(-TITLE_PAD))
            .flex()
            .when(c.end, |d| d.justify_end())
            .when(i == 0, |d| d.pl(px(ARROW)))
            .child(title)
    });
    div()
        .flex_none()
        .h(px(ROW + 4.))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(GAP))
        .border_b_1()
        .border_color(p.edge)
        .text_color(p.muted)
        .children(titles)
}

/// `el` as wide as `column` says, and `more` wider if it is fixed.
fn sized<E: Styled>(el: E, column: &Column, more: f32) -> E {
    match column.width {
        Some(w) => el.w(px(w + more)).flex_none(),
        None => el.flex_1().min_w_0(),
    }
}

/// One row: its folder arrow, its cells, the selection's fill, and a double click that opens it.
fn row(
    entry: &TreeEntry,
    selected: bool,
    columns: &[Column],
    cells: &[Cell],
    open: impl Fn(SharedString, &mut App) + 'static,
    p: &Palette,
    list: &str,
) -> impl IntoElement {
    let id = entry.item().id.clone();
    let arrow = match (entry.is_folder(), entry.is_expanded()) {
        (false, _) => None,
        (true, true) => Some(Icon::ChevronDown),
        (true, false) => Some(Icon::ChevronRight),
    };
    let cells = columns.iter().zip(cells).enumerate().map(|(i, (c, cell))| {
        let lead = (i == 0).then(|| {
            let slot = div().flex_none().w(px(ARROW)).flex().items_center();
            div()
                .flex_none()
                .pl(px(INDENT * entry.depth() as f32))
                .child(slot.children(arrow.map(|a| a.draw(12., p.muted))))
        });
        let name = || named(list, format!("row-{id}-{i}"));
        sized(div(), c, 0.)
            .flex()
            .items_center()
            .whitespace_nowrap()
            .when(i > 0, |d| d.text_color(p.muted))
            .children(lead)
            .child(content(cell, c, name, selected, p))
    });
    // The selection takes the cursor's flat fill in the chosen colour: no shadow, as rows lie flat.
    let state = look::State {
        cursor: selected,
        ..Default::default()
    };
    let fills = look::Fills {
        text: p.ink,
        chosen: p.chosen,
        cursor: p.chosen.1,
    };
    let name = named(list, format!("row-{id}"));
    let el = div()
        .id(name.clone())
        .group(ROW_GROUP)
        .probe(name.clone())
        .h(px(ROW))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(GAP))
        .rounded(px(crate::RADIUS));
    look::item(el, name, state, fills, p.paper, true, p)
        .children(cells)
        .on_click(move |e, _, cx| {
            if e.click_count() == 2 {
                open(id.clone(), cx);
            }
        })
}

/// A cell's content, cut short with an ellipsis, or its chips cut at the cell's edge.
fn content(
    cell: &Cell,
    column: &Column,
    name: impl Fn() -> SharedString,
    selected: bool,
    p: &Palette,
) -> impl IntoElement {
    // A chip on a lit row goes one step darker than the row, so it never sinks into the selection or the hover.
    let chip = match selected {
        true => look::deeper(p.chosen.1, p),
        false => p.hover,
    };
    let lit = look::deeper(p.hover, p);
    let fit = div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .overflow_hidden()
        .when(column.end, |d| d.justify_end());
    match cell {
        Cell::Text(text) => fit.child(div().min_w_0().text_ellipsis().child(text.clone())),
        Cell::Tags(tags) => fit
            .gap(px(4.))
            .children(tags.iter().enumerate().map(|(n, tag)| {
                div()
                    .probe(SharedString::from(format!("{}-tag-{n}", name())))
                    .flex_none()
                    .h(px(CHIP))
                    .px(px(6.))
                    .flex()
                    .items_center()
                    .rounded(px(5.))
                    .bg(chip)
                    .when(!selected, |d| d.group_hover(ROW_GROUP, |s| s.bg(lit)))
                    .text_color(p.muted)
                    .text_size(px(12.))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child(tag.clone())
            })),
    }
}

/// `what` under the list's name, if it has one.
fn named(list: &str, what: String) -> SharedString {
    match list {
        "" => what.into(),
        list => format!("{list}-{what}").into(),
    }
}
