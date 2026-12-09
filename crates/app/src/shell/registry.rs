//! App-wide state: document store, notebooks, the tabs, and windows.
use super::quit::save_on_exit;
pub(super) use super::quit::{Ask, save_or_ask};
pub use super::quit::{quit_on_signal, request_quit, watch_exit_status};
#[cfg(test)]
pub(super) use super::recent_notes::set_recent_file_for_test;
pub use super::recent_notes::{caret_of, read_recent, set_recent};
pub(super) use super::recent_notes::{forget, forget_under, left, moved, opened, recent};
use super::{Arrival, Shell, doc::find};
use gpui::{AnyWindowHandle, App, AppContext, Entity, EntityId, Global, Task, WeakEntity};
use notebook::Scope;
use runtime::{
    CanonicalPath, ConfigFile, DocumentStore, ListedNotebook, Notebook, RecentNotes, RecentWriter,
};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

struct Store(Entity<DocumentStore>);
impl Global for Store {}

#[derive(Default)]
pub(super) struct Notebooks {
    by_scope: BTreeMap<Scope, WeakEntity<Notebook>>,
    /// The folders `config.toml` lists, with symbolic links resolved.
    listed: Arc<Vec<PathBuf>>,
    /// The names `config.toml` gives some of them.
    names: Arc<HashMap<PathBuf, String>>,
    /// The colours `config.toml` names for some of them.
    themes: Arc<HashMap<PathBuf, String>>,
    /// The config the app edits: the user's, unless a test gives another.
    config: Option<ConfigFile>,
    /// Trash folder that tests use in place of the OS trash.
    bin: Option<PathBuf>,
    shells: Vec<(AnyWindowHandle, WeakEntity<Shell>)>,
    pub(super) recent: RecentNotes,
    /// None when the list did not read, so a broken file is never written over.
    pub(super) recent_writer: Option<RecentWriter>,
    pub(super) quit_task: Option<Task<()>>,
    use_os_watcher: bool,
    #[cfg(test)]
    pub(super) quit_count: usize,
}
impl Global for Notebooks {}

pub(super) fn notebooks_mut(cx: &mut App) -> Option<&mut Notebooks> {
    cx.has_global::<Notebooks>()
        .then(|| cx.global_mut::<Notebooks>())
}

pub fn store(cx: &App) -> Entity<DocumentStore> {
    cx.global::<Store>().0.clone()
}

pub fn init_store(cx: &mut App) {
    init_runtime(cx, true);
}

pub(super) fn init_runtime(cx: &mut App, use_os_watcher: bool) {
    if cx.try_global::<Store>().is_none() {
        let store = cx.new(|_| DocumentStore::new());
        cx.set_global(Store(store));
    }
    if cx.try_global::<Notebooks>().is_none() {
        cx.set_global(Notebooks {
            use_os_watcher,
            ..Default::default()
        });
        cx.on_app_quit(save_on_exit).detach();
    }
}

pub(super) fn bin(cx: &App) -> Option<PathBuf> {
    cx.try_global::<Notebooks>().and_then(|n| n.bin.clone())
}

#[cfg(test)]
pub(super) fn set_bin_for_test(dir: PathBuf, cx: &mut App) {
    if let Some(n) = notebooks_mut(cx) {
        n.bin = Some(dir);
    }
}

pub(super) fn live_notebooks(cx: &App) -> Vec<Entity<Notebook>> {
    cx.try_global::<Notebooks>()
        .map(|n| {
            n.by_scope
                .values()
                .filter_map(WeakEntity::upgrade)
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn all_live_shells(cx: &App) -> Vec<(AnyWindowHandle, Entity<Shell>)> {
    live_shells(None, cx)
}

pub(super) fn live_shell_at(path: &std::path::Path, cx: &App) -> Option<Entity<Shell>> {
    live_shells(None, cx)
        .into_iter()
        .find(|(_, s)| s.read(cx).path.as_path() == path)
        .map(|(_, s)| s)
}

/// Look up `path` in already-open live notebook indexes without touching disk.
pub(super) fn indexed_note(path: &std::path::Path, cx: &App) -> Option<notebook::Note> {
    for nb in live_notebooks(cx) {
        let snap = nb.read(cx).snapshot();
        if let Some(n) = snap.notes().iter().find(|n| !n.heading && n.path == path) {
            return Some(n.clone());
        }
    }
    None
}

#[cfg(test)]
pub(super) fn quit_count_for_test(cx: &App) -> usize {
    cx.try_global::<Notebooks>().map_or(0, |n| n.quit_count)
}

pub(super) fn acquire_notebook(scope: Scope, cx: &mut App) -> Entity<Notebook> {
    if let Some(existing) = cx
        .try_global::<Notebooks>()
        .and_then(|n| n.by_scope.get(&scope))
        .and_then(WeakEntity::upgrade)
    {
        return existing;
    }
    let source = if cx
        .try_global::<Notebooks>()
        .is_some_and(|n| n.use_os_watcher)
    {
        runtime::WatchSource::Os
    } else {
        runtime::WatchSource::Channel(async_channel::unbounded().1)
    };
    let notebook = Notebook::open(scope.clone(), store(cx), source, cx);
    if cx.has_global::<Notebooks>() {
        let n = cx.global_mut::<Notebooks>();
        n.by_scope.retain(|_, v| v.upgrade().is_some());
        n.by_scope.insert(scope, notebook.downgrade());
    }
    notebook
}

/// Take `listed` as the notebooks the config lists, for the notes opened from now on.
pub fn set_listed(listed: Vec<ListedNotebook>, cx: &mut App) {
    if let Some(n) = notebooks_mut(cx) {
        let named = listed
            .iter()
            .filter_map(|l| Some((l.path.clone(), l.name.clone()?)));
        n.names = Arc::new(named.collect());
        let themed = listed
            .iter()
            .filter_map(|l| Some((l.path.clone(), l.theme.clone()?)));
        n.themes = Arc::new(themed.collect());
        n.listed = Arc::new(listed.into_iter().map(|l| l.path).collect());
    }
}

/// The config the app edits.
pub(super) fn config_file(cx: &App) -> Option<ConfigFile> {
    let given = cx.try_global::<Notebooks>().and_then(|n| n.config.clone());
    given.or_else(ConfigFile::user)
}

#[cfg(test)]
pub(super) fn set_config_file_for_test(file: ConfigFile, cx: &mut App) {
    if let Some(n) = notebooks_mut(cx) {
        n.config = Some(file);
    }
}

/// The names the config gives listed notebooks, by folder.
pub(super) fn names(cx: &App) -> Arc<HashMap<PathBuf, String>> {
    cx.try_global::<Notebooks>()
        .map(|n| Arc::clone(&n.names))
        .unwrap_or_default()
}

/// The colour of the notebook at `root`'s tab: its theme's.
pub(super) fn notebook_color(root: &std::path::Path, cx: &App) -> (gpui::Hsla, gpui::Hsla) {
    notebook_theme(root, cx).tab()
}

/// The theme of the notebook at `root`: the one the config names, else one picked by its folder's name.
pub(super) fn notebook_theme(root: &std::path::Path, cx: &App) -> note_page::theme::Theme {
    let named = cx
        .try_global::<Notebooks>()
        .and_then(|n| n.themes.get(root).cloned());
    let folder = root.file_name().map(|n| n.to_string_lossy().into_owned());
    named
        .and_then(|name| note_page::theme::named(&name))
        .unwrap_or_else(|| note_page::theme::for_folder(&folder.unwrap_or_default()))
}

pub(super) fn listed(cx: &App) -> Arc<Vec<PathBuf>> {
    cx.try_global::<Notebooks>()
        .map(|n| Arc::clone(&n.listed))
        .unwrap_or_default()
}

pub(super) fn register_shell(handle: AnyWindowHandle, weak: WeakEntity<Shell>, cx: &mut App) {
    if cx.has_global::<Notebooks>() {
        let n = cx.global_mut::<Notebooks>();
        n.shells.retain(|(_, w)| w.upgrade().is_some());
        n.shells.push((handle, weak));
    }
}

pub(super) fn live_shells(
    skip: Option<EntityId>,
    cx: &App,
) -> Vec<(AnyWindowHandle, Entity<Shell>)> {
    cx.try_global::<Notebooks>()
        .map(|n| {
            n.shells
                .iter()
                .filter_map(|(h, w)| w.upgrade().map(|e| (*h, e)))
                .filter(|(_, e)| Some(e.entity_id()) != skip)
                .collect()
        })
        .unwrap_or_default()
}

pub fn focus_existing(path: &CanonicalPath, cx: &mut App) -> bool {
    focus_open_note(path, None, Arrival::Id(None), cx)
}

pub(super) fn is_open_elsewhere(path: &CanonicalPath, skip: Option<EntityId>, cx: &App) -> bool {
    live_shells(skip, cx)
        .into_iter()
        .any(|(_, s)| s.read(cx).path == *path)
}

pub(super) fn focus_open_note(
    path: &CanonicalPath,
    skip: Option<EntityId>,
    arrival: Arrival,
    cx: &mut App,
) -> bool {
    let Some((handle, shell)) = live_shells(skip, cx)
        .into_iter()
        .find(|(_, s)| s.read(cx).path == *path)
    else {
        return false;
    };
    handle
        .update(cx, |_, window, cx| {
            let (page, path) = (shell.read(cx).page.clone(), shell.read(cx).path.clone());
            let at = match arrival {
                Arrival::Caret(at) => Some(at),
                Arrival::Id(id) => find(&page, path.as_path(), id.as_deref(), cx)
                    .ok()
                    .flatten(),
            };
            if let Some(at) = at {
                page.update(cx, |p, cx| {
                    p.set_caret(p.text().floor_char_boundary(at.min(p.text().len())), cx);
                });
            }
            window.activate_window();
            cx.activate(true);
        })
        .is_ok()
}
