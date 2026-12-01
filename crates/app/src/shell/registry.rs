//! Process-wide globals: shared document store, per-notebook index/watcher registry, and session persistence.
use super::Shell;
use gpui::{App, AppContext, Entity, EntityId, Global, WeakEntity};
use runtime::{DocumentStore, FolderWatcher, IoPool, NotebookIndex, SessionEntry};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Shared process-wide document store installed as a GPUI global.
pub struct Store(pub Entity<DocumentStore>);

impl Global for Store {}

struct SharedNotebook {
    index: WeakEntity<NotebookIndex>,
    watcher: Option<WeakEntity<FolderWatcher>>,
}

/// Shares one `NotebookIndex` and one `FolderWatcher` per notebook root across windows,
/// plus weak handles to open `Shell`s so quit and session snapshots never re-borrow a window on the stack.
#[derive(Default)]
struct Notebooks {
    by_root: BTreeMap<PathBuf, SharedNotebook>,
    shells: Vec<WeakEntity<Shell>>,
}

impl Global for Notebooks {}

/// Install the shared document store and notebook registry if not already configured.
pub fn init_store(cx: &mut App, io: IoPool) {
    if cx.try_global::<Store>().is_none() {
        let store = cx.new(|_| DocumentStore::new(io));
        cx.set_global(Store(store));
    }
    if cx.try_global::<Notebooks>().is_none() {
        cx.set_global(Notebooks::default());
    }
}

/// Acquire (or create) the shared `NotebookIndex` and `FolderWatcher` for `root`.
pub(super) fn acquire_notebook(
    root: PathBuf,
    io: IoPool,
    cx: &mut App,
) -> (Entity<NotebookIndex>, Option<Entity<FolderWatcher>>) {
    if let Some(notebooks) = cx.try_global::<Notebooks>()
        && let Some(entry) = notebooks.by_root.get(&root)
        && let Some(index) = entry.index.upgrade()
    {
        let watcher = entry.watcher.as_ref().and_then(WeakEntity::upgrade);
        return (index, watcher);
    }
    let index = cx.new(|_| NotebookIndex::new(root.clone(), io));
    let watcher = if io == IoPool::Blocking {
        FolderWatcher::spawn(root.clone(), cx).ok()
    } else {
        None
    };
    if let Some(w) = &watcher {
        index.update(cx, |idx, cx| idx.attach_watcher(w, cx));
    }
    index.update(cx, |idx, cx| idx.start_scan(cx));
    if cx.has_global::<Notebooks>() {
        let notebooks = cx.global_mut::<Notebooks>();
        notebooks.by_root.retain(|_, v| v.index.upgrade().is_some());
        notebooks.by_root.insert(
            root,
            SharedNotebook {
                index: index.downgrade(),
                watcher: watcher.as_ref().map(Entity::downgrade),
            },
        );
    }
    (index, watcher)
}

pub(super) fn register_shell(shell: WeakEntity<Shell>, cx: &mut App) {
    if cx.has_global::<Notebooks>() {
        let notebooks = cx.global_mut::<Notebooks>();
        notebooks.shells.retain(|w| w.upgrade().is_some());
        notebooks.shells.push(shell);
    }
}

pub(super) fn live_other_shells(skip: Option<EntityId>, cx: &App) -> Vec<Entity<Shell>> {
    let Some(notebooks) = cx.try_global::<Notebooks>() else {
        return Vec::new();
    };
    notebooks
        .shells
        .iter()
        .filter_map(WeakEntity::upgrade)
        .filter(|e| Some(e.entity_id()) != skip)
        .collect()
}

/// Snapshot all open `Shell` windows as session entries without re-borrowing `skip`.
pub(super) fn collect_session(
    current: Option<SessionEntry>,
    skip: Option<EntityId>,
    cx: &App,
) -> Vec<SessionEntry> {
    let mut out = Vec::new();
    if let Some(entry) = current {
        out.push(entry);
    }
    for shell in live_other_shells(skip, cx) {
        let s = shell.read(cx);
        out.push(SessionEntry {
            path: s.path.clone(),
            caret: s.page.read(cx).editor.sel.head,
        });
    }
    out
}

/// Persist the current open windows to the per-user session file off the UI thread (production only).
pub fn persist_session(cx: &mut App) {
    persist_entries(collect_session(None, None, cx), cx);
}

pub(super) fn persist_entries(entries: Vec<SessionEntry>, cx: &mut App) {
    let Some(store) = cx.try_global::<Store>().map(|s| s.0.clone()) else {
        return;
    };
    let io = store.read(cx).io();
    if io != IoPool::Blocking {
        return;
    }
    let Some(file) = runtime::default_session_path() else {
        return;
    };
    let bg = cx.background_executor().clone();
    cx.spawn(async move |_| {
        let _ = io
            .run(&bg, move || runtime::save_session(&file, &entries))
            .await;
    })
    .detach();
}
