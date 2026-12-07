//! A notebook's notes as a list or a tree of folders, filtered by title or tag and sorted, with the commands on its
//! rows. The notebook's page and a note's drawer each draw one.
use super::history::Listing;
pub(super) use super::notebook_rows::matches;
use super::notebook_rows::{
    View, columns, compare, folders, inside, modified, note_row, relative, row_shown,
};
use super::registry::acquire_notebook;
use gpui::{
    AnyWindowHandle, App, AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement,
    Render, SharedString, Styled, Subscription, Task, Window, div,
};
use note_page::style;
use notebook::{Index, Scope};
use runtime::Notebook;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use ui_kit::{InputEvent, InputState, ListEvent, ListState, list};

/// How long the page waits after the notebook changes before it reads when its notes changed.
const SETTLE: Duration = Duration::from_millis(250);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotebookEvent {
    Open(PathBuf),
    /// A row's menu or in-place rename opened (`true`) or finished (`false`), locking or unlocking a floating drawer.
    Lock(bool),
}

/// What a column shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Title,
    Folder,
    Tags,
    Modified,
}

/// A note in the notebook, as the page lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub path: PathBuf,
    pub title: String,
    pub titled: bool,
    /// Its folder inside the notebook, with `/` between names, and empty at the top.
    pub folder: String,
    pub tags: Vec<String>,
    pub id: Option<String>,
}

pub struct NotebookTree {
    pub(super) root: PathBuf,
    pub(super) filter: Entity<InputState>,
    pub(super) view: View,
    /// In a drawer, the note the window shows.
    current: Option<PathBuf>,
    _blur: Option<Subscription>,
    pub(super) list: Entity<ListState>,
    pub(super) notes: Vec<Note>,
    /// Every folder in the notebook, inside its root, with notes or without.
    folders: Vec<String>,
    modified: HashMap<PathBuf, SystemTime>,
    sort: (Key, bool),
    ready: bool,
    reading: bool,
    /// The row left selected, to select again once the notebook is read.
    pick: Option<Option<SharedString>>,
    pub(super) menu: Option<super::notebook_commands::Open>,
    pub(super) error: Option<String>,
    /// Row to select once it appears, e.g. after a rename.
    pub(super) reveal: Option<SharedString>,
    /// Edit the revealed row's name once it is selected, as for a new folder.
    pub(super) edit_revealed: bool,
    /// True when the active inline edit renames the file on disk without changing `#+title:`.
    pub(super) rename_file_only: bool,
    /// Target folder for an in-place new note currently being named.
    pub(super) pending_new_note: Option<PathBuf>,
    window: AnyWindowHandle,
    pub(super) _work: Option<Task<()>>,
    _notebook: Entity<Notebook>,
    _events: [Subscription; 3],
    _read: Option<Task<()>>,
}

impl EventEmitter<NotebookEvent> for NotebookTree {}

impl NotebookTree {
    /// The notes as `listing` left them: filtered, as a tree or a list, and the row selected.
    pub fn new(listing: Listing, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let notebook = acquire_notebook(Scope::Folder(listing.root.clone()), cx);
        let filter =
            cx.new(|cx| InputState::new(window, cx).placeholder("Filter by title or #tag"));
        filter.update(cx, |f, cx| f.set_value(listing.filter.clone(), window, cx));
        let view = View::page(listing.tree);
        let list = cx.new(|cx| ListState::new(columns(view), cx));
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
        let mut page = NotebookTree {
            root: listing.root,
            filter,
            view,
            current: None,
            _blur: None,
            list,
            notes: Vec::new(),
            folders: Vec::new(),
            modified: HashMap::new(),
            sort: (Key::Modified, true),
            ready: false,
            reading: false,
            pick: Some(listing.selected),
            menu: None,
            error: None,
            reveal: None,
            edit_revealed: false,
            rename_file_only: false,
            pending_new_note: None,
            window: window.window_handle(),
            _work: None,
            _notebook: notebook.clone(),
            _events: events,
            _read: None,
        };
        page.load(&notebook.read(cx).snapshot(), cx);
        page
    }

    /// The notebook's tree, by title, for a note's drawer.
    pub fn side(root: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let listing = Listing {
            root,
            tree: true,
            ..Listing::default()
        };
        let mut page = Self::new(listing, window, cx);
        let view = View {
            tree: true,
            side: true,
            width: super::drawer::WIDTH,
        };
        (page.view, page.sort, page.pick) = (view, (Key::Title, false), None);
        page.list.update(cx, |l, cx| {
            l.set_columns(columns(view), cx);
        });
        let within = page.list.read(cx).focus_handle();
        page._blur = Some(cx.on_focus_out(&within, window, |p, _, _, cx| p.back_to_current(cx)));
        page.show(cx);
        page
    }

    /// The keys left the drawer: its selection goes back to the note the window shows, unless a menu or a name
    /// typed in place took them.
    fn back_to_current(&mut self, cx: &mut Context<Self>) {
        if self.menu.is_some() || self.list.read(cx).editing().is_some() {
            return;
        }
        if let Some(path) = &self.current {
            let id = runtime::encode_path(path).into();
            self.list.update(cx, |l, cx| l.select(&id, cx));
        }
    }

    /// Show the columns a drawer `width` px wide has room for.
    pub(super) fn fit(&mut self, width: f32, cx: &mut Context<Self>) {
        let wider = View { width, ..self.view };
        if self.view.side && wider.keys() != self.view.keys() {
            self.view = wider;
            let columns = columns(wider);
            self.list.update(cx, |l, cx| l.set_columns(columns, cx));
            self.show(cx);
        }
        self.view.width = width;
    }

    /// Whether the notes show under their folders.
    pub(super) fn tree(&self) -> bool {
        self.view.tree
    }

    /// Directory where `New note` / `New folder` creates items: selected folder, selected note's
    /// folder in tree view, else the notebook root.
    pub(super) fn target_dir(&self, cx: &App) -> PathBuf {
        let Some(selected) = self.list.read(cx).selected(cx) else {
            return self.root.clone();
        };
        if let Some(rel) = selected.strip_prefix(super::notebook_commands::FOLDER_ID) {
            return self.root.join(rel);
        }
        if self.view.tree
            && let Some(path) = runtime::decode_path(&selected)
            && let Some(parent) = path.parent()
            && parent.starts_with(&self.root)
        {
            return parent.to_path_buf();
        }
        self.root.clone()
    }

    /// Keep current-note highlight and expanded folder state intact when `from` moves to `to`.
    pub(super) fn on_path_moved(&mut self, from: &Path, to: &Path, cx: &mut Context<Self>) {
        if let Some(cur) = &self.current
            && let Some(next) = notebook::remap_path(cur, from, to)
        {
            let id = SharedString::from(runtime::encode_path(&next));
            self.current = Some(next);
            self.list.update(cx, |l, cx| l.set_current(Some(id), cx));
        }
        let rel_from = relative(&self.root, from);
        let rel_to = relative(&self.root, to);
        if !rel_from.is_empty() && !rel_to.is_empty() {
            let from_id = format!("{}{rel_from}", super::notebook_commands::FOLDER_ID);
            let to_id = format!("{}{rel_to}", super::notebook_commands::FOLDER_ID);
            self.list
                .update(cx, |l, _| l.remap_expanded(&from_id, &to_id));
        }
    }

    /// Select the note at `path` once the tree shows it, as the note the window shows.
    pub fn reveal_note(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.current = Some(path.to_path_buf());
        let id = SharedString::from(runtime::encode_path(path));
        self.list
            .update(cx, |l, cx| l.set_current(Some(id.clone()), cx));
        self.reveal = Some(id);
        self.show(cx);
    }

    #[cfg(test)]
    pub(super) fn notebook(&self) -> &Entity<Notebook> {
        &self._notebook
    }

    /// The note at `path` was not there to open: say so, and read the notebook's folder again.
    pub(super) fn gone(&mut self, path: &Path, cx: &mut Context<Self>) {
        let e = std::io::Error::from(std::io::ErrorKind::NotFound);
        self.error = Some(super::shown::open_error(path, &e));
        self._notebook.update(cx, |nb, cx| {
            nb.dispatch_watch_event(&runtime::WatchEvent::Rescan, cx)
        });
        cx.notify();
    }

    /// The notes as they are shown now, for the trail to put back.
    pub fn listing(&self, cx: &App) -> Listing {
        Listing {
            root: self.root.clone(),
            filter: self.filter.read(cx).value().to_string(),
            tree: self.tree(),
            selected: self.list.read(cx).selected(cx),
        }
    }

    /// Give the keys to the list, or to the filter while the list is empty and the filter shows. In a drawer with
    /// nothing selected, the keys start at the note the window shows.
    pub fn focus(tree: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let t = tree.read(cx);
        let (list, filter, side) = (t.list.clone(), t.filter.clone(), t.view.side);
        let current = t.current.clone().filter(|_| side);
        if side || list.read(cx).selected(cx).is_some() {
            list.update(cx, |l, cx| {
                if let Some(path) = current.filter(|_| l.selected(cx).is_none()) {
                    l.select(&runtime::encode_path(&path).into(), cx);
                }
                l.focus(window, cx)
            });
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
                let key = self.view.keys()[*at];
                self.sort = match self.sort {
                    (k, last_first) if k == key => (key, !last_first),
                    _ => (key, key == Key::Modified),
                };
                self.show(cx);
            }
            ListEvent::Menu { id, at } => self.show_menu(id, *at, window, cx),
            ListEvent::Remove(id) => self.trash(id, cx),
            ListEvent::Rename(id) => self.start_rename(id, window, cx),
            ListEvent::Renamed { id, to } => {
                self.rename(id, to, cx);
                cx.emit(NotebookEvent::Lock(false));
            }
            ListEvent::EditCancelled => {
                self.cancel_pending_new_note(cx);
                cx.emit(NotebookEvent::Lock(false));
            }
            ListEvent::Moved { id, into } => self.move_row(id, into.as_deref(), cx),
        }
    }

    /// Show the notes as a tree of folders, or as one list.
    pub(super) fn set_tree(&mut self, tree: bool, cx: &mut Context<Self>) {
        if self.view.tree != tree {
            self.view.tree = tree;
            let columns = columns(self.view);
            self.list.update(cx, |l, cx| l.set_columns(columns, cx));
            self.show(cx);
        }
    }

    /// Take the notebook's notes from `index`, and read when they changed once the notebook settles.
    fn load(&mut self, index: &Index, cx: &mut Context<Self>) {
        let root = self.root.clone();
        let note = |n: &notebook::Note| Note {
            path: n.path.clone(),
            title: n.title.clone(),
            titled: n.titled,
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
        self.folders = index.folders().iter().map(|f| relative(&root, f)).collect();
        self.ready = index.is_ready();
        self.show(cx);
        // Once the notebook is read, its rows are all there to pick the one left selected from.
        if self.ready
            && let Some(pick) = self.pick.take()
        {
            self.select(pick, cx);
        }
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
                });
            }));
        }
    }

    /// List the notes the filter keeps, sorted, as rows.
    pub(super) fn show(&mut self, cx: &mut Context<Self>) {
        let filter = self.filter.read(cx).value().to_string();
        let mut kept: Vec<&Note> = self.notes.iter().filter(|n| matches(n, &filter)).collect();
        let (key, last_first) = self.sort;
        let is_tree = self.tree();
        kept.sort_by(|a, b| {
            let order = compare(key, is_tree, a, b, &self.modified);
            if last_first { order.reverse() } else { order }
        });
        let now = chrono::Local::now();
        let view = self.view;
        let row = |n: &Note| note_row(n, view, self.modified.get(&n.path), now);
        let dirs = match filter.trim().is_empty() {
            true => &self.folders[..],
            false => &[],
        };
        let draft = self.draft_row(view);
        let rows = match is_tree {
            true => folders(
                &kept,
                dirs,
                draft.as_ref().map(|(f, r)| (f.as_str(), r.clone())),
                &row,
            ),
            false => draft
                .into_iter()
                .map(|(_, r)| r)
                .chain(kept.iter().map(|n| row(n)))
                .collect(),
        };
        let at = view.keys().iter().position(|k| *k == key);
        let shows = (self.reveal.as_ref()).is_some_and(|id| row_shown(is_tree, id, &kept, dirs));
        let reveal = if shows { self.reveal.take() } else { None };
        self.list.update(cx, |l, cx| {
            l.set_rows(&rows, cx);
            if let Some(at) = at {
                l.sorted(at, last_first, cx);
            }
            if let Some(id) = &reveal {
                l.select(id, cx);
            }
        });
        if let Some(id) = reveal.filter(|_| std::mem::take(&mut self.edit_revealed)) {
            self.edit_later(id, cx);
        }
        cx.notify();
    }

    /// Edits the row's name once the window can take the keys, as `show` runs where it has none.
    fn edit_later(&mut self, id: SharedString, cx: &mut Context<Self>) {
        let window = self.window;
        cx.spawn(async move |this, cx| {
            let _ = window.update(cx, |_, window, cx| {
                this.update(cx, |p, cx| p.start_rename(&id, window, cx))
            });
        })
        .detach();
    }

    pub(super) fn clear_filter(&mut self, cx: &mut Context<Self>) {
        let (window, filter, page) = (self.window, self.filter.clone(), cx.weak_entity());
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, cx| {
                filter.update(cx, |f, cx| f.set_value(String::new(), window, cx))
            });
            let _ = page.update(cx, |p, cx| p.show(cx));
        });
    }

    fn select(&mut self, id: Option<SharedString>, cx: &mut Context<Self>) {
        if let Some(id) = id {
            self.list.update(cx, |l, cx| l.select(&id, cx));
        }
    }

    /// What the list says when it shows no note.
    pub(super) fn empty(&self, cx: &App) -> &'static str {
        if self.pending_new_note.is_some() {
            return "";
        }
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

impl Render for NotebookTree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let notes = list(&self.list, style::palette())
            .with_menu()
            .removable_by_key()
            .empty(self.empty(cx));
        let notes = if self.view.tree {
            notes.movable()
        } else {
            notes
        };
        let notes = match self.view.side {
            true if self.view.keys().len() == 1 => notes.named("drawer").headless().open_on_click(),
            true => notes.named("drawer").open_on_click(),
            false => notes,
        };
        div()
            .size_full()
            .child(notes)
            .children(self.menu.as_ref().map(|m| m.menu.clone()))
    }
}
