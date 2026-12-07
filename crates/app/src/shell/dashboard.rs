//! The dashboard: the notes opened lately, newest first, and a way to open others. Notebooks are the spine's tabs.
use super::registry::{indexed_note, listed, names, recent};
use super::shown;
use crate::banner::Banner;
use gpui::{
    AppContext, Context, Entity, EventEmitter, FontWeight, IntoElement, ParentElement,
    PathPromptOptions, Render, SharedString, Styled, Subscription, Task, Window, div, px,
};
use note_page::style;
use notebook::Scope;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use ui_kit::Probed;
use ui_kit::{Cell, Column, ListEvent, ListState, Row, list};

/// Probe name and maximum width of the dashboard banner.
pub(super) const BANNER: &str = "banner";
const BANNER_WIDTH: f32 = 360.;

/// What the person asks of the dashboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DashboardEvent {
    /// Open these notes: the first in this window, the others in their own.
    Open(Vec<PathBuf>),
    /// A row's menu opened (`true`) or closed (`false`), locking or unlocking a floating drawer.
    Lock(bool),
}

/// A recent note as the dashboard lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    pub path: PathBuf,
    /// Its title once read, else its file name.
    pub title: String,
    /// Its notebook's name, or nothing for a note in no notebook.
    pub notebook: String,
    pub tags: Vec<String>,
    pub modified: Option<SystemTime>,
}

struct CachedSummary {
    title: String,
    tags: Vec<String>,
}

const TITLE: usize = 0;
const NOTEBOOK: usize = 1;
const TAGS: usize = 2;
const MODIFIED: usize = 3;

/// How wide Home's drawer is before it shows each column beyond the title.
const MODIFIED_FROM: f32 = 380.;
const NOTEBOOK_FROM: f32 = 540.;
const TAGS_FROM: f32 = 700.;

/// The columns, by key: the title, the notebook, the tags, and when the note changed.
fn column(key: usize) -> Column {
    match key {
        TITLE => Column::fill("Title"),
        NOTEBOOK => Column::fixed("Notebook", 160.),
        TAGS => Column::fixed("Tags", 200.),
        _ => Column::fixed("Modified", 100.).end(),
    }
}

/// The columns Home's drawer `width` px wide has room for, by key.
fn keys_for(width: f32) -> Vec<usize> {
    let mut keys = vec![TITLE];
    keys.extend((width >= NOTEBOOK_FROM).then_some(NOTEBOOK));
    keys.extend((width >= TAGS_FROM).then_some(TAGS));
    keys.extend((width >= MODIFIED_FROM).then_some(MODIFIED));
    keys
}

pub struct Dashboard {
    pub(super) recent: Entity<ListState>,
    /// In Home's drawer: notes open on one click, and the columns follow its width.
    side: bool,
    /// The columns shown, by key.
    keys: Vec<usize>,
    /// The recent notes, newest first until sorted, as listed.
    pub(super) entries: Vec<Entry>,
    /// The column the rows are sorted by, last first when true. None keeps them newest first.
    pub(super) sort: Option<(usize, bool)>,
    /// The commands shown for a row, and the row they are for.
    pub(super) menu: Option<super::dashboard_commands::Open>,
    /// Drawn on the full page only, not in Home's drawer.
    banner: Banner,
    _events: Subscription,
    pub(super) _work: Option<Task<()>>,
    _read: Option<Task<()>>,
}

impl EventEmitter<DashboardEvent> for Dashboard {}

impl Dashboard {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_keys(vec![TITLE, NOTEBOOK, TAGS, MODIFIED], window, cx)
    }

    /// Home's drawer: the recent notes, by title, more columns as it widens.
    pub fn side(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut home = Self::with_keys(keys_for(super::drawer::WIDTH), window, cx);
        home.side = true;
        home
    }

    fn with_keys(keys: Vec<usize>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let columns = keys.iter().map(|k| column(*k)).collect();
        let list = cx.new(|cx| ListState::new(columns, cx));
        let paths: Vec<PathBuf> = recent(cx).0.into_iter().map(|n| n.path).collect();
        let entries: Vec<Entry> = paths.iter().map(|p| initial_entry(p, cx)).collect();
        list.update(cx, |l, cx| l.set_rows(&rows(&entries, &keys), cx));
        let _events = cx.subscribe_in(&list, window, |d, _, e: &ListEvent, w, cx| {
            d.on_recent(e, w, cx)
        });
        let mut dashboard = Dashboard {
            recent: list,
            side: false,
            keys,
            entries,
            sort: None,
            menu: None,
            banner: Banner::orgarium(),
            _events,
            _work: None,
            _read: None,
        };
        dashboard.read_entries(cx);
        dashboard
    }

    /// Reload the recent list from the registry so Home's drawer and the dashboard stay live.
    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        let paths: Vec<PathBuf> = recent(cx).0.into_iter().map(|n| n.path).collect();
        self.entries = paths.iter().map(|p| initial_entry(p, cx)).collect();
        self.show(cx);
        self.read_entries(cx);
    }

    /// Read each recent note's metadata (and parse unindexed notes) off the main thread, then list them.
    pub(super) fn read_entries(&mut self, cx: &mut Context<Self>) {
        let items: Vec<(PathBuf, Option<CachedSummary>)> = self
            .entries
            .iter()
            .map(|e| {
                let cached = indexed_note(&e.path, cx).map(|n| CachedSummary {
                    title: n.title,
                    tags: n.tags,
                });
                (e.path.clone(), cached)
            })
            .collect();
        let (folders, names) = (listed(cx), names(cx));
        let read = runtime::spawn_io(cx, move || {
            let home = shown::home();
            items
                .into_iter()
                .map(|(p, cached)| entry(&p, cached, &folders, &names, home.as_deref()))
                .collect::<Vec<_>>()
        });
        self._read = Some(cx.spawn(async move |this, cx| {
            let entries = read.await;
            let _ = this.update(cx, |d, cx| {
                d.entries = entries;
                d.show(cx);
            });
        }));
    }

    /// Give the keys to the recent notes.
    pub fn focus(dashboard: &Entity<Self>, window: &mut Window, cx: &mut gpui::App) {
        let list = dashboard.read(cx).recent.clone();
        list.update(cx, |l, cx| l.focus(window, cx));
    }

    /// Show the columns Home's drawer `width` px wide has room for.
    pub(super) fn fit(&mut self, width: f32, cx: &mut Context<Self>) {
        let keys = keys_for(width);
        if keys != self.keys {
            self.keys = keys;
            let columns = self.keys.iter().map(|k| column(*k)).collect();
            self.recent.update(cx, |l, cx| l.set_columns(columns, cx));
            self.show(cx);
        }
    }

    /// The key of the shown column at `at`.
    pub(super) fn key_at(&self, at: usize) -> usize {
        self.keys.get(at).copied().unwrap_or(TITLE)
    }

    /// Sort by `column`, or the other way if it is the sorted one. Modified sorts newest first at first.
    pub(super) fn sort_by(&mut self, column: usize, cx: &mut Context<Self>) {
        self.sort = match self.sort {
            Some((at, last_first)) if at == column => Some((column, !last_first)),
            _ => Some((column, column == MODIFIED)),
        };
        self.show(cx);
    }

    /// Sort the notes as asked, and list them so.
    pub(super) fn show(&mut self, cx: &mut Context<Self>) {
        if let Some((column, last_first)) = self.sort {
            self.entries.sort_by(|a, b| {
                let order = match column {
                    TITLE => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
                    MODIFIED => a.modified.cmp(&b.modified),
                    NOTEBOOK => a.notebook.to_lowercase().cmp(&b.notebook.to_lowercase()),
                    _ => a.tags.cmp(&b.tags),
                };
                if last_first { order.reverse() } else { order }
            });
        }
        let (sort, entries, keys) = (self.sort, &self.entries, &self.keys);
        let rows = rows(entries, keys);
        let shown = sort
            .and_then(|(key, last_first)| Some((keys.iter().position(|k| *k == key)?, last_first)));
        self.recent.update(cx, |l, cx| {
            l.set_rows(&rows, cx);
            if let Some((column, last_first)) = shown {
                l.sorted(column, last_first, cx);
            }
        });
    }

    /// Ask the OS for notes to open.
    fn open_files(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Open".into()),
        });
        self._work = Some(cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await {
                let _ = this.update(cx, |_, cx| cx.emit(DashboardEvent::Open(paths)));
            }
        }));
    }
}

impl Render for Dashboard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = style::palette();
        let open_file = ui_kit::Button::new("open-file", "Open file…", p)
            .on_click(cx.listener(|d, _, _, cx| d.open_files(cx)));
        let notes = list(&self.recent, p)
            .with_menu()
            .removable()
            .empty("The notes you open show up here.");
        if self.side {
            let notes = notes.named("home").open_on_click();
            let notes = if self.keys.len() == 1 {
                notes.headless()
            } else {
                notes
            };
            return div()
                .size_full()
                .child(notes)
                .children(self.menu.as_ref().map(|m| m.menu.clone()));
        }
        let notes = notes.named("recent");
        div()
            .size_full()
            .flex()
            .flex_col()
            .px(px(8.))
            .pb(px(8.))
            .child(
                div()
                    .probe(BANNER)
                    .flex_none()
                    .flex()
                    .justify_center()
                    .px(px(8.))
                    .pt(px(28.))
                    .pb(px(16.))
                    .child(self.banner.draw(BANNER_WIDTH)),
            )
            .child(bar("Recent notes", open_file))
            .child(div().flex_1().min_h_0().child(notes))
            .children(self.menu.as_ref().map(|m| m.menu.clone()))
    }
}

/// A section's title, with its button at the right.
fn bar(title: &'static str, button: ui_kit::Button) -> impl IntoElement {
    div()
        .flex_none()
        .h(px(36.))
        .px(px(8.))
        .flex()
        .items_center()
        .justify_between()
        .font_family(style::SANS)
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(style::ink())
        .child(title)
        .child(button)
}

/// A note seeded from the live index when available, else its file name until read.
fn initial_entry(path: &Path, cx: &gpui::App) -> Entry {
    let mut e = unread(path);
    if let Some(note) = indexed_note(path, cx) {
        (e.title, e.tags) = (note.title, note.tags);
    }
    e
}

/// A note before its file is read: its file name and nothing else.
fn unread(path: &Path) -> Entry {
    Entry {
        path: path.to_path_buf(),
        title: notebook::stem(path),
        notebook: String::new(),
        tags: Vec::new(),
        modified: None,
    }
}

/// A note with its file metadata read: reuses indexed title/tags when available, else parses disk.
fn entry(
    path: &Path,
    cached: Option<CachedSummary>,
    listed: &[PathBuf],
    names: &std::collections::HashMap<PathBuf, String>,
    home: Option<&Path>,
) -> Entry {
    let mut e = unread(path);
    match cached {
        Some(CachedSummary { title, tags }) => (e.title, e.tags) = (title, tags),
        None => {
            if let Ok(summary) = notebook::read_summary(path) {
                (e.title, e.tags) = (summary.title, summary.tags);
            }
        }
    }
    e.modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    if let Scope::Folder(root) = Scope::for_note(path, listed) {
        e.notebook = shown::notebook(&root, names, home);
    }
    e
}

/// One row a note, with the cells of the columns `keys`: its title, notebook, tags, and when it changed.
fn rows(entries: &[Entry], keys: &[usize]) -> Vec<Row> {
    let now = chrono::Local::now();
    let cell = |e: &Entry, key: usize| match key {
        TITLE => e.title.clone().into(),
        NOTEBOOK => e.notebook.clone().into(),
        TAGS => Cell::Tags(e.tags.iter().map(|t| t.clone().into()).collect()),
        _ => e
            .modified
            .map(|t| shown::modified(t, now))
            .unwrap_or_default()
            .into(),
    };
    let row = |e: &Entry| Row {
        id: SharedString::from(runtime::encode_path(&e.path)),
        cells: keys.iter().map(|k| cell(e, *k)).collect(),
        ..Row::default()
    };
    entries.iter().map(row).collect()
}
