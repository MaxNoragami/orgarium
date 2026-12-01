//! Shell page lifecycle, store/index event handling, saving, and multi-window close/quit flushing.
use super::registry::{
    Store, acquire_notebook, collect_session, live_other_shells, persist_entries, register_shell,
};
use super::{Arrival, Miss, Shell, header::Control};
use gpui::{App, AppContext, Context, Entity, Window};
use note_page::{NoteRef, PageEvent, TextPage};
use notebook::{Index, IndexSnapshot, Place};
use runtime::{
    CanonicalPath, ContentHash, DocumentStore, FlushItem, IndexEvent, NotebookIndex, SaveError,
    SessionEntry, StoreEvent,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const QUIT_FLUSH_DEADLINE: Duration = Duration::from_secs(2);

impl Shell {
    /// Open `path` in a new shell (used by tests).
    #[cfg(test)]
    pub fn open(
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> std::io::Result<Self> {
        Self::open_at(path, None, window, cx)
    }

    /// Open `path` in a new shell, restoring `caret` if provided.
    pub fn open_at(
        path: PathBuf,
        caret: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> std::io::Result<Self> {
        let path = CanonicalPath::resolve(&path)?;
        let (text, base_hash) = match runtime::read_note(&path)? {
            Some((t, h)) => (t, Some(h)),
            None => (String::new(), None),
        };
        Ok(Self::build(path, text, base_hash, caret, window, cx))
    }

    /// Fallback empty shell used only when a secondary window open fails and is immediately removed.
    pub fn open_empty(path: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let path = CanonicalPath::resolve(&path).unwrap_or_else(|_| {
            CanonicalPath::resolve(Path::new(".")).expect("current dir resolves")
        });
        Self::build(path, String::new(), None, None, window, cx)
    }

    fn build(
        path: CanonicalPath,
        text: String,
        base_hash: Option<ContentHash>,
        caret: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let store = cx.global::<Store>().0.clone();
        let io = store.read(cx).io();
        let root = notebook::root_for(path.as_path());
        let (index, watcher) = acquire_notebook(root, io, cx);
        let snap = index.read(cx).snapshot();
        let page = Self::page(path.as_path(), text, &snap, cx);
        let doc = page.read(cx).editor.note.doc().clone();
        let rev = page.read(cx).editor.note.revision();
        index.update(cx, |idx, cx| idx.update_from_doc(&path, &doc, cx));
        let snap = index.read(cx).snapshot();
        page.update(cx, |p, cx| {
            offer(p, &snap, path.as_path(), cx);
            if let Some(at) = caret {
                let len = p.text().len();
                p.set_caret(p.text().floor_char_boundary(at.min(len)), cx);
            }
        });
        store.update(cx, |s, _| s.register(path.clone(), base_hash, rev));
        window.focus(&gpui::Focusable::focus_handle(&page, cx), cx);
        let events = cx.subscribe_in(&page, window, Self::on_page);
        let store_events = cx.subscribe(&store, Self::on_store);
        let index_events = cx.subscribe(&index, Self::on_index);
        let watch_events = watcher
            .as_ref()
            .map(|w| cx.subscribe_in(w, window, Self::on_watch));
        register_shell(cx.entity().downgrade(), cx);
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

    /// A page for `text`, offering the notes `path` can link to.
    fn page(
        path: &Path,
        text: String,
        snap: &Arc<IndexSnapshot>,
        cx: &mut Context<Self>,
    ) -> Entity<TextPage> {
        cx.new(|cx| {
            let mut page = TextPage::new(text, cx);
            page.set_transparent();
            offer(&mut page, snap, path, cx);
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
                let path = self.path.clone();
                let rev = *rev;
                let weak_page = self.page.downgrade();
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

    /// Switch the shared notebook index and watcher when navigation enters a different notebook root.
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
            .map(|w| cx.subscribe_in(w, window, Self::on_watch));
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
        self.sync_notebook(&path, window, cx);
        let snap = self.index.read(cx).snapshot();
        let page = Self::page(path.as_path(), text, &snap, cx);
        let doc = page.read(cx).editor.note.doc().clone();
        self.index
            .update(cx, |idx, cx| idx.update_from_doc(&path, &doc, cx));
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
        let snap = self.index.read(cx).snapshot();
        page.update(cx, |p, cx| {
            offer(p, &snap, path.as_path(), cx);
            if let Some(at) = at {
                p.set_caret(at, cx);
            }
        });
        let rev = page.read(cx).editor.note.revision();
        self.store
            .update(cx, |s, _| s.register(path.clone(), Some(hash), rev));
        window.focus(&gpui::Focusable::focus_handle(&page, cx), cx);
        self._events = cx.subscribe_in(&page, window, Self::on_page);
        self.page = page;
        self.path = path;
        self.conflict = false;
        self.pending_reload = None;
        self.error = None;
        self.save_session_now(cx);
        cx.notify();
        Ok(())
    }

    fn save_session_now(&self, cx: &mut Context<Self>) {
        let current = SessionEntry {
            path: self.path.clone(),
            caret: self.page.read(cx).editor.sel.head,
        };
        let entries = collect_session(Some(current), Some(cx.entity_id()), cx);
        persist_entries(entries, cx);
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
        self.save_session_now(cx);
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
        self.save_session_now(cx);
        let all_clean = {
            let store = self.store.read(cx);
            items.iter().all(|it| store.is_clean(&it.path))
        };
        if all_clean {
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

/// Where `id` is on `page`, as just read from `path`.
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

/// Give `page`, the note at `from`, the notes it can link to and the names of the notes its links lead to, sharing `snap` via `Arc` with zero disk I/O.
fn offer(page: &mut TextPage, snap: &Arc<IndexSnapshot>, from: &Path, cx: &mut Context<TextPage>) {
    page.set_notes(notes_for(snap, from), cx);
    let (snap, from) = (Arc::clone(snap), from.to_path_buf());
    page.set_link_names(move |target| snap.title_of(target, &from), cx);
}

/// Link targets offered by `[[` completion in the note at `from`.
fn notes_for(snap: &IndexSnapshot, from: &Path) -> Vec<NoteRef> {
    snap.notes()
        .iter()
        .filter(|n| n.path != from || n.heading)
        .map(|n| {
            let rel = n.path.strip_prefix(snap.root()).unwrap_or(&n.path);
            let detail = rel.with_extension("").display().to_string();
            NoteRef {
                title: n.title.clone().into(),
                target: Index::target(n, from),
                detail: detail.into(),
            }
        })
        .collect()
}
