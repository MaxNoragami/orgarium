//! A notebook's page: its notes as a list or as a tree of folders, filtered by title or tag, sorted by any column.
use super::history::Listing;
use super::registry::{acquire_notebook, names};
use super::shown;
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, Task, Window, div, px,
};
use note_page::style;
use notebook::{Index, Scope};
use runtime::Notebook;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use ui_kit::{
    Button, Cell, Column, Icon, InputEvent, InputState, ListEvent, ListState, Row, Segmented,
    field, list,
};

/// How long the page waits after the notebook changes before it reads when its notes changed.
const SETTLE: Duration = Duration::from_millis(250);

/// What the person asks of the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotebookEvent {
    Open(PathBuf),
}

/// What a column shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Key {
    Title,
    Folder,
    Tags,
    Modified,
}

/// A note in the notebook, as the page lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Note {
    pub path: PathBuf,
    pub title: String,
    /// Its folder inside the notebook, with `/` between names, and empty at the top.
    pub folder: String,
    pub tags: Vec<String>,
    /// Its Org ID, for a link that lasts wherever it moves.
    pub id: Option<String>,
}

pub struct NotebookPage {
    pub(super) root: PathBuf,
    pub(super) name: String,
    pub(super) filter: Entity<InputState>,
    pub(super) tree: bool,
    pub(super) list: Entity<ListState>,
    pub(super) notes: Vec<Note>,
    modified: HashMap<PathBuf, SystemTime>,
    sort: (Key, bool),
    ready: bool,
    reading: bool,
    /// The row to select once the notes first have their times and so their order: the one left selected, or the
    /// first.
    pick: Option<Option<SharedString>>,
    /// The commands shown for a row.
    pub(super) menu: Option<super::notebook_commands::Open>,
    /// Why the last command did not happen.
    pub(super) error: Option<String>,
    /// The row to select once the notebook shows it, such as one just renamed.
    pub(super) reveal: Option<SharedString>,
    pub(super) _work: Option<Task<()>>,
    _notebook: Entity<Notebook>,
    _events: [Subscription; 3],
    _read: Option<Task<()>>,
}

impl EventEmitter<NotebookEvent> for NotebookPage {}

impl NotebookPage {
    /// The page as `listing` left it: its filter, the tree or the list, and the row selected.
    pub fn new(listing: Listing, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let notebook = acquire_notebook(Scope::Folder(listing.root.clone()), cx);
        let filter =
            cx.new(|cx| InputState::new(window, cx).placeholder("Filter by title or #tag"));
        filter.update(cx, |f, cx| f.set_value(listing.filter.clone(), window, cx));
        let list = cx.new(|cx| ListState::new(columns(listing.tree), cx));
        let events = [
            cx.subscribe_in(
                &filter,
                window,
                |p, _, e: &InputEvent, window, cx| match e {
                    InputEvent::Change => p.show(cx),
                    InputEvent::PressEnter { .. } => {
                        p.list.clone().update(cx, |l, cx| l.focus(window, cx))
                    }
                    _ => {}
                },
            ),
            cx.subscribe_in(&list, window, |p, _, e: &ListEvent, w, cx| {
                p.on_list(e, w, cx)
            }),
            cx.subscribe(&notebook, |p, _, index: &Arc<Index>, cx| p.load(index, cx)),
        ];
        let name = shown::notebook(&listing.root, &names(cx), shown::home().as_deref());
        let mut page = NotebookPage {
            root: listing.root,
            name,
            filter,
            tree: listing.tree,
            list,
            notes: Vec::new(),
            modified: HashMap::new(),
            sort: (Key::Modified, true),
            ready: false,
            reading: false,
            pick: Some(listing.selected),
            menu: None,
            error: None,
            reveal: None,
            _work: None,
            _notebook: notebook.clone(),
            _events: events,
            _read: None,
        };
        page.load(&notebook.read(cx).snapshot(), cx);
        page
    }

    #[cfg(test)]
    pub(super) fn notebook(&self) -> &Entity<Notebook> {
        &self._notebook
    }

    /// The page as it is now, for the trail to put back.
    pub fn listing(&self, cx: &App) -> Listing {
        Listing {
            root: self.root.clone(),
            filter: self.filter.read(cx).value().to_string(),
            tree: self.tree,
            selected: self.list.read(cx).selected(cx),
        }
    }

    /// Give the keys to the list, or to the filter while the list is empty.
    pub fn focus(page: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let (list, filter) = (page.read(cx).list.clone(), page.read(cx).filter.clone());
        if list.read(cx).selected(cx).is_some() {
            list.update(cx, |l, cx| l.focus(window, cx));
        } else {
            filter.update(cx, |f, cx| f.focus(window, cx));
        }
    }

    fn on_list(&mut self, event: &ListEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        match event {
            ListEvent::Open(id) => {
                if let Some(path) = runtime::decode_path(id) {
                    cx.emit(NotebookEvent::Open(path));
                }
            }
            ListEvent::Sort(at) => {
                let key = keys(self.tree)[*at];
                self.sort = match self.sort {
                    (k, last_first) if k == key => (key, !last_first),
                    _ => (key, key == Key::Modified),
                };
                self.show(cx);
            }
            ListEvent::Menu { id, at } => self.show_menu(id, *at, window, cx),
            ListEvent::Remove(id) => self.trash(id, cx),
            ListEvent::Rename(id) => self.start_rename(id, window, cx),
            ListEvent::Renamed { id, to } => self.rename(id, to, cx),
        }
    }

    /// Show the notes as a tree of folders, or as one list.
    pub(super) fn set_tree(&mut self, tree: bool, cx: &mut Context<Self>) {
        if self.tree != tree {
            self.tree = tree;
            self.list
                .update(cx, |l, cx| l.set_columns(columns(tree), cx));
            self.show(cx);
        }
    }

    /// Take the notebook's notes from `index`, and read when they changed once the notebook settles.
    fn load(&mut self, index: &Index, cx: &mut Context<Self>) {
        let root = self.root.clone();
        let note = |n: &notebook::Note| Note {
            path: n.path.clone(),
            title: n.title.clone(),
            folder: inside(&root, &n.path),
            tags: n.tags.clone(),
            id: n.id.clone(),
        };
        self.notes = index
            .notes()
            .iter()
            .filter(|n| !n.heading)
            .map(note)
            .collect();
        self.ready = index.is_ready();
        self.show(cx);
        if !self.reading {
            self.reading = true;
            self._read = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SETTLE).await;
                let Ok(paths) = this.read_with(cx, |p, _| {
                    p.notes.iter().map(|n| n.path.clone()).collect::<Vec<_>>()
                }) else {
                    return;
                };
                let read = cx
                    .update(|cx| runtime::spawn_io(cx, move || modified(&paths)))
                    .await;
                let _ = this.update(cx, |p, cx| {
                    (p.modified, p.reading) = (read, false);
                    p.show(cx);
                    if let Some(pick) = p.pick.take() {
                        p.select(pick.or_else(|| p.first(cx)), cx);
                    }
                });
            }));
        }
    }

    /// List the notes the filter keeps, sorted, as rows.
    pub(super) fn show(&mut self, cx: &mut Context<Self>) {
        let filter = self.filter.read(cx).value().to_string();
        let mut kept: Vec<&Note> = self.notes.iter().filter(|n| matches(n, &filter)).collect();
        let (key, last_first) = self.sort;
        kept.sort_by(|a, b| {
            let order = compare(key, a, b, &self.modified);
            if last_first { order.reverse() } else { order }
        });
        let now = chrono::Local::now();
        let row = |n: &Note| note_row(n, self.tree, self.modified.get(&n.path), now);
        let rows = match self.tree {
            true => folders(&kept, &row),
            false => kept.iter().map(|n| row(n)).collect(),
        };
        let at = keys(self.tree).iter().position(|k| *k == key);
        let shows = self.reveal.as_ref().is_some_and(|id| self.shows(id, &kept));
        let reveal = if shows { self.reveal.take() } else { None };
        self.list.update(cx, |l, cx| {
            l.set_rows(&rows, cx);
            if let Some(at) = at {
                l.sorted(at, last_first, cx);
            }
            if let Some(id) = reveal {
                l.select(&id, cx);
            }
        });
        cx.notify();
    }

    fn select(&mut self, id: Option<SharedString>, cx: &mut Context<Self>) {
        if let Some(id) = id {
            self.list.update(cx, |l, cx| l.select(&id, cx));
        }
    }

    /// The id of the first note listed.
    fn first(&self, cx: &App) -> Option<SharedString> {
        let filter = self.filter.read(cx).value().to_string();
        let (key, last_first) = self.sort;
        let kept = self.notes.iter().filter(|n| matches(n, &filter));
        let first = kept.min_by(|a, b| {
            let order = compare(key, a, b, &self.modified);
            if last_first { order.reverse() } else { order }
        });
        first
            .filter(|_| !self.tree)
            .map(|n| runtime::encode_path(&n.path).into())
    }

    /// Whether the rows of `kept` hold the row `id`: a note's, or a folder's that holds one.
    fn shows(&self, id: &str, kept: &[&Note]) -> bool {
        match id.strip_prefix(super::notebook_commands::FOLDER_ID) {
            Some(rel) => {
                self.tree
                    && kept
                        .iter()
                        .any(|n| n.folder == rel || n.folder.starts_with(&format!("{rel}/")))
            }
            None => kept.iter().any(|n| runtime::encode_path(&n.path) == id),
        }
    }

    /// What the list says when it shows no note.
    fn empty(&self, cx: &App) -> &'static str {
        match (
            self.ready,
            self.notes.is_empty(),
            self.filter.read(cx).value().is_empty(),
        ) {
            (false, true, _) => "Reading the notebook…",
            (true, true, _) => "No notes yet.",
            (_, false, false) => "No note matches the filter.",
            _ => "",
        }
    }
}

impl Render for NotebookPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = style::palette();
        let root = self.root.clone();
        let name = Button::new("notebook-name", self.name.clone(), p)
            .about(shown::folder(&self.root, shown::home().as_deref()))
            .on_click(move |_, _, cx| cx.reveal_path(&root));
        let view = Segmented::new("view", "View", p)
            .tabs()
            .item(self.view_button("view-list", Icon::List, "List", false, cx))
            .item(self.view_button("view-tree", Icon::ListTree, "Tree, by folder", true, cx));
        let bar = div()
            .flex_none()
            .h(px(36.))
            .px(px(4.))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().flex_none().child(name))
            .child(self.failure())
            .child(div().w(px(240.)).child(field(&self.filter, &p, window, cx)))
            .child(div().flex_none().w(px(80.)).child(view))
            .child(self.new_note_button(cx));
        let notes = list(&self.list, p)
            .with_menu()
            .removable_by_key()
            .empty(self.empty(cx));
        div()
            .size_full()
            .flex()
            .flex_col()
            .px(px(8.))
            .pb(px(8.))
            .font_family(style::SANS)
            .text_size(px(13.))
            .child(bar)
            .child(div().flex_1().min_h_0().child(notes))
            .children(self.menu.as_ref().map(|m| m.menu.clone()))
    }
}

impl NotebookPage {
    fn view_button(
        &self,
        id: &'static str,
        icon: Icon,
        name: &'static str,
        tree: bool,
        cx: &mut Context<Self>,
    ) -> Button {
        Button::new(id, "", style::palette())
            .icon(icon)
            .label(name)
            .on(self.tree == tree)
            .on_click(cx.listener(move |p, _, _, cx| p.set_tree(tree, cx)))
    }
}

/// The columns the list shows, and what each shows.
fn keys(tree: bool) -> &'static [Key] {
    match tree {
        true => &[Key::Title, Key::Tags, Key::Modified],
        false => &[Key::Title, Key::Folder, Key::Tags, Key::Modified],
    }
}

fn columns(tree: bool) -> Vec<Column> {
    let column = |k: &Key| match k {
        Key::Title => Column::fill("Title"),
        Key::Folder => Column::fixed("Folder", 160.),
        Key::Tags => Column::fixed("Tags", 200.),
        Key::Modified => Column::fixed("Modified", 100.).end(),
    };
    keys(tree).iter().map(column).collect()
}

fn note_row(
    n: &Note,
    tree: bool,
    modified: Option<&SystemTime>,
    now: chrono::DateTime<chrono::Local>,
) -> Row {
    let when = modified
        .map(|t| shown::modified(*t, now))
        .unwrap_or_default();
    let tags = Cell::Tags(n.tags.iter().map(|t| t.clone().into()).collect());
    let cells = match tree {
        true => vec![n.title.clone().into(), tags, when.into()],
        false => vec![
            n.title.clone().into(),
            n.folder.clone().into(),
            tags,
            when.into(),
        ],
    };
    Row {
        id: runtime::encode_path(&n.path).into(),
        cells,
        children: Vec::new(),
    }
}

/// The notes under their folders: the folders first, by name, then the notes in their order.
fn folders(notes: &[&Note], row: &dyn Fn(&Note) -> Row) -> Vec<Row> {
    #[derive(Default)]
    struct Dir<'a> {
        dirs: BTreeMap<String, Dir<'a>>,
        notes: Vec<&'a Note>,
    }
    fn rows(dir: &Dir, at: &str, row: &dyn Fn(&Note) -> Row) -> Vec<Row> {
        let mut names: Vec<&String> = dir.dirs.keys().collect();
        names.sort_by_key(|n| n.to_lowercase());
        let folder = |name: &&String| {
            let path = if at.is_empty() {
                (*name).clone()
            } else {
                format!("{at}/{name}")
            };
            Row {
                id: SharedString::from(format!("{}{path}", super::notebook_commands::FOLDER_ID)),
                cells: vec![(*name).clone().into()],
                children: rows(&dir.dirs[*name], &path, row),
            }
        };
        let mut out: Vec<Row> = names.iter().map(folder).collect();
        out.extend(dir.notes.iter().map(|n| row(n)));
        out
    }
    let mut top = Dir::default();
    for note in notes {
        let mut dir = &mut top;
        for name in note.folder.split('/').filter(|s| !s.is_empty()) {
            dir = dir.dirs.entry(name.to_owned()).or_default();
        }
        dir.notes.push(note);
    }
    rows(&top, "", row)
}

/// Whether `note` is one the filter keeps: every word in its title, and every `#tag` among its tags, any case.
pub(super) fn matches(note: &Note, filter: &str) -> bool {
    let title = note.title.to_lowercase();
    filter.split_whitespace().all(|word| {
        let word = word.to_lowercase();
        match word.strip_prefix('#') {
            Some(tag) => note.tags.iter().any(|t| t.to_lowercase().starts_with(tag)),
            None => title.contains(&word),
        }
    })
}

fn compare(
    key: Key,
    a: &Note,
    b: &Note,
    modified: &HashMap<PathBuf, SystemTime>,
) -> std::cmp::Ordering {
    let text = |s: &str| s.to_lowercase();
    match key {
        Key::Title => text(&a.title).cmp(&text(&b.title)),
        Key::Folder => text(&a.folder).cmp(&text(&b.folder)),
        Key::Tags => a.tags.cmp(&b.tags),
        Key::Modified => modified.get(&a.path).cmp(&modified.get(&b.path)),
    }
}

/// `note`'s folder inside `root`, with `/` between names, and empty at the top.
fn inside(root: &Path, note: &Path) -> String {
    let dir = note.parent().and_then(|d| d.strip_prefix(root).ok());
    let names = dir
        .into_iter()
        .flat_map(|d| d.iter())
        .map(|n| n.to_string_lossy());
    names.collect::<Vec<_>>().join("/")
}

/// When each file at `paths` changed, for those that can be read.
fn modified(paths: &[PathBuf]) -> HashMap<PathBuf, SystemTime> {
    let changed = |p: &PathBuf| Some((p.clone(), std::fs::metadata(p).ok()?.modified().ok()?));
    paths.iter().filter_map(changed).collect()
}
