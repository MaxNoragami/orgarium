//! Process-wide globals: document store, shared per-notebook index/watcher, window routing, and serialized session persistence.
use super::{Arrival, Shell, doc::find};
use gpui::{AnyWindowHandle, App, AppContext, Entity, EntityId, Global, Task, WeakEntity};
use runtime::{
    CanonicalPath, DocumentStore, FolderWatcher, IoPool, NotebookIndex, SessionEntry, SessionWriter,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

struct Store(Entity<DocumentStore>);
impl Global for Store {}

struct SharedNotebook {
    index: WeakEntity<NotebookIndex>,
    watcher: Option<WeakEntity<FolderWatcher>>,
}

#[derive(Default)]
struct Notebooks {
    by_root: BTreeMap<PathBuf, SharedNotebook>,
    shells: Vec<(AnyWindowHandle, WeakEntity<Shell>)>,
    session: Option<Entity<SessionWriter>>,
}

impl Global for Notebooks {}

/// Return the shared process-wide document store.
pub fn store(cx: &App) -> Entity<DocumentStore> {
    cx.global::<Store>().0.clone()
}

/// Install the shared document store, notebook registry, and serialized session writer.
pub fn init_store(cx: &mut App, io: IoPool) {
    if cx.try_global::<Store>().is_none() {
        let store = cx.new(|cx| DocumentStore::new(io, cx));
        cx.set_global(Store(store));
    }
    if cx.try_global::<Notebooks>().is_none() {
        let session = (io == IoPool::Blocking)
            .then(runtime::default_session_path)
            .flatten()
            .map(|file| cx.new(|_| SessionWriter::new(file, io)));
        cx.set_global(Notebooks {
            session,
            ..Default::default()
        });
    }
}

#[cfg(test)]
pub(super) fn set_store_for_test(store: Entity<DocumentStore>, cx: &mut App) {
    cx.set_global(Store(store));
}

#[cfg(test)]
pub(super) fn set_session_writer_for_test(writer: Entity<SessionWriter>, cx: &mut App) {
    if !cx.has_global::<Notebooks>() {
        cx.set_global(Notebooks::default());
    }
    cx.global_mut::<Notebooks>().session = Some(writer);
}

pub(super) fn acquire_notebook(
    root: PathBuf,
    io: IoPool,
    cx: &mut App,
) -> (Entity<NotebookIndex>, Option<Entity<FolderWatcher>>) {
    if let Some(notebooks) = cx.try_global::<Notebooks>()
        && let Some(entry) = notebooks.by_root.get(&root)
        && let Some(index) = entry.index.upgrade()
    {
        return (index, entry.watcher.as_ref().and_then(WeakEntity::upgrade));
    }
    let index = cx.new(|_| NotebookIndex::new(root.clone(), io));
    let watcher = (io == IoPool::Blocking).then(|| FolderWatcher::spawn(root.clone(), io, cx));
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

pub(super) fn register_shell(handle: AnyWindowHandle, weak: WeakEntity<Shell>, cx: &mut App) {
    if cx.has_global::<Notebooks>() {
        let notebooks = cx.global_mut::<Notebooks>();
        notebooks.shells.retain(|(_, w)| w.upgrade().is_some());
        notebooks.shells.push((handle, weak));
    }
}

pub(super) fn live_other_shells(skip: Option<EntityId>, cx: &App) -> Vec<Entity<Shell>> {
    cx.try_global::<Notebooks>()
        .map(|n| {
            n.shells
                .iter()
                .filter_map(|(_, w)| w.upgrade())
                .filter(|e| Some(e.entity_id()) != skip)
                .collect()
        })
        .unwrap_or_default()
}

/// Focus an existing window already owning `path` (used by IPC open-or-focus).
pub fn focus_existing(path: &CanonicalPath, cx: &mut App) -> bool {
    focus_open_note(path, None, Arrival::Id(None), cx)
}

/// Focus a different open window already owning `path`, applying `arrival` without touching its dirty buffer.
pub(super) fn focus_open_note(
    path: &CanonicalPath,
    skip: Option<EntityId>,
    arrival: Arrival,
    cx: &mut App,
) -> bool {
    let Some(owner) = cx
        .try_global::<Store>()
        .and_then(|s| s.0.read(cx).owner_of(path, cx))
    else {
        return false;
    };
    if Some(owner) == skip {
        return false;
    }
    let handle = cx.try_global::<Notebooks>().and_then(|n| {
        n.shells
            .iter()
            .find(|(_, w)| w.entity_id() == owner && w.upgrade().is_some())
            .map(|(h, _)| *h)
    });
    let Some(win) = handle.and_then(|h| h.downcast::<Shell>()) else {
        return false;
    };
    win.update(cx, |s, window, cx| {
        let at = match arrival {
            Arrival::Caret(at) => Some(at),
            Arrival::Id(id) => find(&s.page, s.path.as_path(), id.as_deref(), cx)
                .ok()
                .flatten(),
        };
        if let Some(at) = at {
            s.page.update(cx, |p, cx| {
                let len = p.text().len();
                p.set_caret(p.text().floor_char_boundary(at.min(len)), cx);
            });
        }
        window.activate_window();
        cx.activate(true);
    })
    .is_ok()
}

pub(super) fn collect_session(
    current: Option<SessionEntry>,
    skip: Option<EntityId>,
    cx: &App,
) -> Vec<SessionEntry> {
    let mut entries: Vec<SessionEntry> = current.into_iter().collect();
    for shell in live_other_shells(skip, cx) {
        let s = shell.read(cx);
        entries.push(SessionEntry {
            path: s.path.clone(),
            caret: s.page.read(cx).editor.sel.head,
        });
    }
    entries
}

/// Queue a serialized session snapshot off the UI thread (production only).
pub fn persist_session(cx: &mut App) {
    enqueue_session(collect_session(None, None, cx), cx);
}

pub(super) fn enqueue_session(entries: Vec<SessionEntry>, cx: &mut App) {
    if let Some(writer) = cx.try_global::<Notebooks>().and_then(|n| n.session.clone()) {
        writer.update(cx, |w, cx| w.enqueue(entries, cx));
    }
}

pub(super) fn flush_session_with(
    current: Option<SessionEntry>,
    skip: Option<EntityId>,
    deadline: Duration,
    cx: &mut App,
) -> Option<Task<()>> {
    let writer = cx
        .try_global::<Notebooks>()
        .and_then(|n| n.session.clone())?;
    let entries = collect_session(current, skip, cx);
    Some(writer.update(cx, |w, cx| w.flush(entries, deadline, cx)))
}
