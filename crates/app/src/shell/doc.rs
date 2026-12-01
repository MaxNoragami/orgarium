//! Shell page lifecycle, store/index event handling, shared notebook registry, saving, and quit/close flushing.
use super::{Arrival, Miss, Shell, header::Control};
use gpui::{App, AppContext, Context, Entity, EntityId, Global, WeakEntity, Window};
use note_page::{NoteRef, PageEvent, TextPage};
use notebook::{Index, Place};
use runtime::{
    CanonicalPath, ContentHash, DocumentStore, FlushItem, FolderWatcher, IndexEvent, IoPool,
    NotebookIndex, SaveError, SessionEntry, StoreEvent,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const QUIT_FLUSH_DEADLINE: Duration = Duration::from_secs(2);

/// Shared process-wide document store installed as a GPUI global.
struct Store(Entity<DocumentStore>);

impl Global for Store {}

struct SharedNotebook {
    index: WeakEntity<NotebookIndex>,
    watcher: Option<WeakEntity<FolderWatcher>>,
}

/// Shares one `NotebookIndex` and `FolderWatcher` per notebook root across windows,
/// plus weak `Shell` handles so quit and session snapshots never re-borrow a window on the stack.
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

fn acquire_notebook(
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
    let watcher = (io == IoPool::Blocking)
        .then(|| FolderWatcher::spawn(root.clone(), cx).ok())
        .flatten();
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

fn live_other_shells(skip: Option<EntityId>, cx: &App) -> Vec<Entity<Shell>> {
    cx.try_global::<Notebooks>()
        .map(|n| {
            n.shells
                .iter()
                .filter_map(WeakEntity::upgrade)
                .filter(|e| Some(e.entity_id()) != skip)
                .collect()
        })
        .unwrap_or_default()
}

/// Persist all open windows to the per-user session file off the UI thread (production only).
pub fn persist_session(cx: &mut App) {
    persist_session_with(None, None, cx);
}

fn persist_session_with(current: Option<SessionEntry>, skip: Option<EntityId>, cx: &mut App) {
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
    let mut entries: Vec<SessionEntry> = current.into_iter().collect();
    for shell in live_other_shells(skip, cx) {
        let s = shell.read(cx);
        entries.push(SessionEntry {
            path: s.path.clone(),
            caret: s.page.read(cx).editor.sel.head,
        });
    }
    let bg = cx.background_executor().clone();
    cx.spawn(async move |_| {
        let _ = io
            .run(&bg, move || runtime::save_session(&file, &entries))
            .await;
    })
    .detach();
}

impl Shell {
    /// Open `path` in a new shell (used by tests).
    #[cfg(test)]
    pub fn open(
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> std::io::Result<Self> {
        let path = CanonicalPath::resolve(&path)?;
        let (text, base_hash) =
            runtime::read_note(&path)?.map_or_else(|| (String::new(), None), |(t, h)| (t, Some(h)));
        Ok(Self::new(path, text, base_hash, None, window, cx))
    }

    /// Construct a shell for an already-read note, optionally restoring `caret`.
    pub fn new(
        path: CanonicalPath,
        text: String,
        base_hash: Option<ContentHash>,
        caret: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let store = cx.global::<Store>().0.clone();
        let io = store.read(cx).io();
        let (index, watcher) = acquire_notebook(notebook::root_for(path.as_path()), io, cx);
        let page = Self::new_page(text, cx);
        install_page(&index, &store, &path, base_hash, &page, caret, window, cx);
        let events = cx.subscribe_in(&page, window, Self::on_page);
        let store_events = cx.subscribe(&store, Self::on_store);
        let index_events = cx.subscribe(&index, Self::on_index);
        let watch_events = watcher
            .as_ref()
            .map(|w| cx.subscribe_in(w, window, |s, _, e, w, cx| s.handle_watch_event(e, w, cx)));
        let weak = cx.entity().downgrade();
        if cx.has_global::<Notebooks>() {
            let notebooks = cx.global_mut::<Notebooks>();
            notebooks.shells.retain(|w| w.upgrade().is_some());
            notebooks.shells.push(weak);
        }
        Self {
            path,
            page,
            store,
            error: None,
            conflict: false,
            pending_nav: None,
            pending_close: None,
            pending_reload: None,
            pending_reload_task: None,
            index,
            _watcher: watcher,
            history: Default::default(),
            controls: Control::ALL.iter().map(|_| cx.focus_handle()).collect(),
            _events: events,
            _store_events: store_events,
            _index_events: index_events,
            _watch_events: watch_events,
        }
    }

    fn new_page(text: String, cx: &mut Context<Self>) -> Entity<TextPage> {
        cx.new(|cx| {
            let mut page = TextPage::new(text, cx);
            page.set_transparent();
            page
        })
    }

    fn on_page(
        &mut self,
        _: &Entity<TextPage>,
        event: &PageEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            PageEvent::Changed(rev) => {
                let (path, rev, weak_page) = (self.path.clone(), *rev, self.page.downgrade());
                self.store.update(cx, |store, cx| {
                    store.mark_edited(
                        &path,
                        rev,
                        move |cx| {
                            weak_page.upgrade().map(|p| {
                                let p = p.read(cx);
                                (p.editor.note.revision(), p.text().to_owned())
                            })
                        },
                        cx,
                    );
                });
            }
            PageEvent::Open(target) => self.follow(target, window, cx),
        }
    }

    fn on_store(&mut self, _: Entity<DocumentStore>, event: &StoreEvent, cx: &mut Context<Self>) {
        match event {
            StoreEvent::Saved { path, .. } if *path == self.path => {
                let doc = self.page.read(cx).editor.note.doc().clone();
                self.index
                    .update(cx, |idx, cx| idx.update_from_doc(path, &doc, cx));
                self.conflict = false;
                self.error = None;
                cx.notify();
            }
            StoreEvent::Conflict { path } if *path == self.path => {
                self.conflict = true;
                self.fail(SaveError::Conflict.to_string(), cx);
            }
            StoreEvent::Error { path, message } if *path == self.path => {
                self.fail(message.clone(), cx);
            }
            _ => {}
        }
    }

    fn on_index(&mut self, _: Entity<NotebookIndex>, event: &IndexEvent, cx: &mut Context<Self>) {
        let IndexEvent::Updated(snap) = event;
        let path = self.path.as_path();
        self.page.update(cx, |page, cx| offer(page, snap, path, cx));
    }

    /// Whether an open overlay or document lease blocks leaving or replacing this note.
    pub(super) fn is_blocked(&self, cx: &App) -> bool {
        self.page.read(cx).has_overlay() || self.store.read(cx).is_leased(&self.path)
    }

    /// Current revision and text snapshot for saving.
    pub(super) fn snapshot(&self, cx: &App) -> (u64, String) {
        let page = self.page.read(cx);
        (page.editor.note.revision(), page.text().to_owned())
    }

    fn sync_notebook(&mut self, path: &CanonicalPath, window: &mut Window, cx: &mut Context<Self>) {
        let new_root = notebook::root_for(path.as_path());
        if self.index.read(cx).root() == new_root.as_path() {
            return;
        }
        let io = self.store.read(cx).io();
        let (index, watcher) = acquire_notebook(new_root, io, cx);
        self._index_events = cx.subscribe(&index, Self::on_index);
        self._watch_events = watcher
            .as_ref()
            .map(|w| cx.subscribe_in(w, window, |s, _, e, w, cx| s.handle_watch_event(e, w, cx)));
        self.index = index;
        self._watcher = watcher;
    }

    /// Single gate for swapping the active page; enforces leases and updates the store and index.
    pub(super) fn commit_open(
        &mut self,
        path: CanonicalPath,
        text: String,
        hash: ContentHash,
        arrival: Arrival,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), Miss> {
        if self.is_blocked(cx) {
            return Err(Miss::Leased);
        }
        let page = Self::new_page(text, cx);
        let at = match arrival {
            Arrival::Caret(at) => Some(at),
            Arrival::Id(id) => match find(&page, path.as_path(), id.as_deref(), cx) {
                Ok(at) => at,
                Err(e) => {
                    self.fail(e, cx);
                    return Err(Miss::NoId);
                }
            },
        };
        self.sync_notebook(&path, window, cx);
        install_page(
            &self.index,
            &self.store,
            &path,
            Some(hash),
            &page,
            at,
            window,
            cx,
        );
        self._events = cx.subscribe_in(&page, window, Self::on_page);
        self.page = page;
        self.path = path;
        self.conflict = false;
        self.pending_reload = None;
        self.error = None;
        self.save_session(cx);
        cx.notify();
        Ok(())
    }

    fn save_session(&self, cx: &mut Context<Self>) {
        let entry = SessionEntry {
            path: self.path.clone(),
            caret: self.page.read(cx).editor.sel.head,
        };
        persist_session_with(Some(entry), Some(cx.entity_id()), cx);
    }

    pub(super) fn fail(&mut self, error: String, cx: &mut Context<Self>) {
        self.error = Some(error);
        cx.notify();
    }

    /// Trigger an immediate off-thread save (Ctrl+S / Cmd+S).
    pub fn save_now(&mut self, cx: &mut Context<Self>) {
        let (rev, text) = self.snapshot(cx);
        let path = self.path.clone();
        self.store
            .update(cx, |s, cx| s.save_now(&path, rev, text, cx))
            .detach();
    }

    /// Close this window immediately if clean, or flush dirty changes asynchronously and then close.
    pub fn request_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.is_blocked(cx) {
            return false;
        }
        self.save_session(cx);
        if self.store.read(cx).is_clean(&self.path) {
            return true;
        }
        let (rev, text) = self.snapshot(cx);
        let path = self.path.clone();
        let leave = self
            .store
            .update(cx, |s, cx| s.prepare_leave(&path, rev, text, false, cx));
        self.pending_close = Some(cx.spawn_in(window, async move |_, cx| {
            if leave.await.is_ok() {
                let _ = cx.update(|window, _| window.remove_window());
            }
        }));
        false
    }

    /// Flush all dirty open windows concurrently within a deadline, persist the session, and quit.
    pub fn request_quit(&mut self, cx: &mut Context<Self>) {
        if self.is_blocked(cx) {
            return;
        }
        let (rev, text) = self.snapshot(cx);
        let mut items = vec![FlushItem {
            path: self.path.clone(),
            rev,
            text,
        }];
        for shell in live_other_shells(Some(cx.entity_id()), cx) {
            let s = shell.read(cx);
            if s.is_blocked(cx) {
                return;
            }
            let (rev, text) = s.snapshot(cx);
            items.push(FlushItem {
                path: s.path.clone(),
                rev,
                text,
            });
        }
        self.save_session(cx);
        if items
            .iter()
            .all(|it| self.store.read(cx).is_clean(&it.path))
        {
            cx.quit();
            return;
        }
        let flush = self
            .store
            .update(cx, |s, cx| s.flush_all(items, QUIT_FLUSH_DEADLINE, cx));
        self.pending_close = Some(cx.spawn(async move |_, cx| {
            if flush.await.is_ok() {
                cx.update(|cx| cx.quit());
            }
        }));
    }
}

#[allow(clippy::too_many_arguments)]
fn install_page(
    index: &Entity<NotebookIndex>,
    store: &Entity<DocumentStore>,
    path: &CanonicalPath,
    base_hash: Option<ContentHash>,
    page: &Entity<TextPage>,
    caret: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) {
    let (doc, rev) = {
        let note = &page.read(cx).editor.note;
        (note.doc().clone(), note.revision())
    };
    index.update(cx, |idx, cx| idx.update_from_doc(path, &doc, cx));
    let snap = index.read(cx).snapshot();
    page.update(cx, |p, cx| {
        offer(p, &snap, path.as_path(), cx);
        if let Some(at) = caret {
            let len = p.text().len();
            p.set_caret(p.text().floor_char_boundary(at.min(len)), cx);
        }
    });
    store.update(cx, |s, _| s.register(path.clone(), base_hash, rev));
    window.focus(&gpui::Focusable::focus_handle(page, cx), cx);
}

fn find(
    page: &Entity<TextPage>,
    path: &Path,
    id: Option<&str>,
    cx: &Context<Shell>,
) -> Result<Option<usize>, String> {
    let note = &page.read(cx).editor.note;
    let Some(id) = id else { return Ok(None) };
    match notebook::locate(note.doc(), id) {
        Some(Place::Note) => Ok(None),
        Some(Place::Heading(i)) => Ok(note.block(i).map(|(_, r)| r.start)),
        None => Err(format!("{}: no ID {id}", path.display())),
    }
}

/// Share `snap` via `Arc` for `[[` completion and link-title lookup with zero disk I/O.
fn offer(page: &mut TextPage, snap: &Arc<Index>, from: &Path, cx: &mut Context<TextPage>) {
    let notes = snap
        .notes()
        .iter()
        .filter(|n| n.path != from || n.heading)
        .map(|n| {
            let rel = n.path.strip_prefix(snap.root()).unwrap_or(&n.path);
            NoteRef {
                title: n.title.clone().into(),
                target: Index::target(n, from),
                detail: rel.with_extension("").display().to_string().into(),
            }
        })
        .collect();
    page.set_notes(notes, cx);
    let (snap, from) = (Arc::clone(snap), from.to_path_buf());
    page.set_link_names(move |target| snap.title_of(target, &from), cx);
}
