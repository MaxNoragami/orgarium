//! Rows in columns, with folders that open, on GPUI Kit's headless tree. Enter or a double click opens a row.
mod view;
use crate::{InputEvent, InputState};
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Pixels, Point, ScrollStrategy,
    SharedString, Subscription, Window, actions,
};
use gpui_base::actions::Confirm;
use gpui_base::{TreeEvent, TreeItem, TreeState};
use std::cell::{Cell as Slot, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
pub use view::{List, list};

actions!(kit_list, [Open, Rename, Remove, Menu]);

/// The width of a button at the end of a row, and of the space the titles leave for it.
pub(crate) const BUTTON: f32 = 24.;

/// Key context of a focused list, which GPUI Kit's tree names.
pub const LIST: &str = gpui_base::tree_key_context();

/// The height of a row and of the column titles.
pub const ROW: f32 = 28.;
/// How far each level of folders sits in.
pub(crate) const INDENT: f32 = 16.;
/// The width of a folder's arrow, kept free on every row so the titles line up.
pub(crate) const ARROW: f32 = 16.;
pub(crate) const GAP: f32 = 12.;
/// The hover group of a row, which its chips follow.
pub(crate) const ROW_GROUP: &str = "kit-list-row";
/// A column title's padding, which its cell gives back, so the title lines up with the text under it.
pub(crate) const TITLE_PAD: f32 = 4.;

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
    /// Show the row's commands at this point: by a right click, its ⋯, or Shift+F10.
    Menu { id: SharedString, at: Point<Pixels> },
    /// Take the row away: by its × or Delete.
    Remove(SharedString),
    /// Rename the row: by F2. The page starts it with [`ListState::edit`].
    Rename(SharedString),
    /// A row's new name, typed in its place: by Enter, or by leaving the field.
    Renamed { id: SharedString, to: String },
}

/// A row's name being typed in its place.
pub(crate) struct Editing {
    pub id: SharedString,
    pub field: Entity<InputState>,
    _events: Subscription,
}

/// A list's rows, its selection, and its open folders, which last while the rows change.
pub struct ListState {
    tree: Entity<TreeState>,
    columns: Rc<Vec<Column>>,
    cells: Rc<RefCell<HashMap<SharedString, Vec<Cell>>>>,
    expanded: HashSet<SharedString>,
    sort: Option<(usize, bool)>,
    pub(crate) editing: Rc<RefCell<Option<Editing>>>,
    /// Where the selected row's ⋯ is, for Shift+F10 to show the menu there.
    pub(crate) anchor: Rc<Slot<Option<Point<Pixels>>>>,
    /// The list's whole box, which holds the focus while the tree or a name typed in place has it.
    pub(crate) within: FocusHandle,
    /// Show the selection though the focus is elsewhere, as in the row's menu.
    pub(crate) held: bool,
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
            editing: Rc::default(),
            anchor: Rc::default(),
            within: cx.focus_handle(),
            held: false,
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

    /// Show the selection while the keys are elsewhere, such as in a menu for the selected row, or stop.
    pub fn hold(&mut self, held: bool, cx: &mut Context<Self>) {
        self.held = held;
        cx.notify();
    }

    /// Give the list the keys.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.tree.update(cx, |tree, cx| tree.focus(window, cx));
    }

    /// Type a new name for the row `id` in its place, starting from `text`, all selected so typing replaces it.
    pub fn edit(
        &mut self,
        id: SharedString,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let field = cx.new(|cx| InputState::new(window, cx));
        field.update(cx, |f, cx| {
            f.set_value(text.to_owned(), window, cx);
            f.focus(window, cx);
            f.select_all(window, cx);
        });
        let named = id.clone();
        let _events = cx.subscribe_in(&field, window, move |l, field, e: &InputEvent, w, cx| {
            if matches!(e, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                let to = field.read(cx).value().trim().to_owned();
                l.stop_editing(w, cx);
                cx.emit(ListEvent::Renamed {
                    id: named.clone(),
                    to,
                });
            }
        });
        *self.editing.borrow_mut() = Some(Editing { id, field, _events });
        cx.notify();
    }

    /// Stop typing a name, and give the list the keys again.
    pub fn stop_editing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.borrow_mut().take().is_some() {
            self.focus(window, cx);
            cx.notify();
        }
    }

    /// The row being renamed, if one is.
    pub fn editing(&self) -> Option<SharedString> {
        self.editing.borrow().as_ref().map(|e| e.id.clone())
    }

    /// Ask for something of the selected row: to take it away, rename it, or show its commands at its ⋯. Not while a
    /// name is typed, whose keys these are.
    fn ask(
        &mut self,
        ask: impl FnOnce(SharedString, Option<Point<Pixels>>) -> Option<ListEvent>,
        cx: &mut Context<Self>,
    ) {
        if self.editing.borrow().is_none()
            && let Some(id) = self.selected(cx)
            && let Some(event) = ask(id, self.anchor.get())
        {
            cx.emit(event);
        }
    }

    /// Enter: a folder opens or closes, and any other row is opened.
    fn open_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.tree.read(cx).selected_entry() else {
            return;
        };
        if self.editing.borrow().is_some() {
            return;
        }
        if entry.is_folder() {
            window.dispatch_action(Box::new(Confirm { secondary: false }), cx);
        } else {
            cx.emit(ListEvent::Open(entry.item().id.clone()));
        }
    }
}
