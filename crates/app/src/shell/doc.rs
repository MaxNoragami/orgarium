//! Shell page lifecycle, store/index event handling, saving, and close/quit flushing.
use super::registry::{
    acquire_notebook, collect_session, enqueue_session, flush_session_with, live_other_shells,
    register_shell, store as global_store,
};
use super::{Arrival, Miss, Shell, header::Control};
use gpui::{App, AppContext, Context, Entity, EntityId, Window};
use note_page::{NoteRef, PageEvent, TextPage};
use notebook::{Index, Place};
use runtime::{
    CanonicalPath, ContentHash, DocumentStore, IndexEvent, NoteReader, NotebookIndex, SaveError,
    SessionEntry, StoreEvent,
};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const QUIT_FLUSH_DEADLINE: Duration = Duration::from_secs(2);

fn page_reader(page: &Entity<TextPage>) -> NoteReader {
    let weak = page.downgrade();
    Box::new(move |cx| {
        weak.upgrade().map(|p| {
            let p = p.read(cx);
            (p.editor.note.revision(), p.text().to_owned())
        })
    })
}

impl Shell {
    /// Open `path` in a new shell (used by tests).
    #[cfg(test)]
    pub fn open(
        path: std::path::PathBuf,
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
        let store = global_store(cx);
        let io = store.read(cx).io();
        let (index, watcher) = acquire_notebook(notebook::root_for(path.as_path()), io, cx);
        let page = Self::new_page(text, cx);
        let owner = cx.entity_id();
        let _ = install_page(
            &index, &store, owner, &path, base_hash, &page, caret, window, cx,
        );
        let events = cx.subscribe_in(&page, window, Self::on_page);
        let store_events = cx.subscribe(&store, Self::on_store);
        let index_events = cx.subscribe(&index, Self::on_index);
        let watch_events = watcher
            .as_ref()
            .map(|w| cx.subscribe_in(w, window, |s, _, e, w, cx| s.handle_watch_event(e, w, cx)));
        register_shell(window.window_handle(), cx.entity().downgrade(), cx);
        Self {
            path,
            page,
            store,
            error: None,
            conflict: false,
            pending_nav: None,
            pending_close: None,
            pending_reload: false,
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
                let (path, rev) = (self.path.clone(), *rev);
                self.store.update(cx, |s, cx| s.mark_edited(&path, rev, cx));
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

    pub(super) fn page_rev(&self, cx: &App) -> u64 {
        self.page.read(cx).editor.note.revision()
    }

    /// True if this shell is still on `path` at `rev` with no blocking overlay or lease.
    pub(super) fn still_at(&self, path: &CanonicalPath, rev: u64, cx: &App) -> bool {
        self.path == *path && self.page_rev(cx) == rev && !self.is_blocked(cx)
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

    /// Single gate for swapping the active page; enforces leases, single ownership, and index updates.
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
        let owner = cx.entity_id();
        if self
            .store
            .read(cx)
            .owner_of(&path, cx)
            .is_some_and(|other| other != owner)
        {
            return Err(Miss::AlreadyOpen);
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
        let old_path = self.path.clone();
        self.sync_notebook(&path, window, cx);
        if install_page(
            &self.index,
            &self.store,
            owner,
            &path,
            Some(hash),
            &page,
            at,
            window,
            cx,
        )
        .is_err()
        {
            return Err(Miss::AlreadyOpen);
        }
        if old_path != path {
            self.store
                .update(cx, |s, cx| s.release_owner(&old_path, owner, cx));
        }
        self._events = cx.subscribe_in(&page, window, Self::on_page);
        self.page = page;
        self.path = path;
        self.conflict = false;
        self.pending_reload = false;
        self.error = None;
        self.save_session(cx);
        cx.notify();
        Ok(())
    }

    fn session_entry(&self, cx: &App) -> SessionEntry {
        SessionEntry {
            path: self.path.clone(),
            caret: self.page.read(cx).editor.sel.head,
        }
    }

    fn save_session(&self, cx: &mut Context<Self>) {
        let entries = collect_session(Some(self.session_entry(cx)), Some(cx.entity_id()), cx);
        enqueue_session(entries, cx);
    }

    pub(super) fn fail(&mut self, error: String, cx: &mut Context<Self>) {
        self.error = Some(error);
        cx.notify();
    }

    /// Trigger an immediate off-thread save (Ctrl+S / Cmd+S).
    pub fn save_now(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone();
        self.store
            .update(cx, |s, cx| s.save_now(&path, cx))
            .detach();
    }

    /// Close this window immediately if clean, or flush live changes asynchronously and revalidate before closing.
    pub fn request_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.is_blocked(cx) {
            return false;
        }
        self.save_session(cx);
        let owner = cx.entity_id();
        let path = self.path.clone();
        if self.store.read(cx).is_clean(&path, cx) {
            self.store
                .update(cx, |s, cx| s.release_owner(&path, owner, cx));
            return true;
        }
        let leave = self
            .store
            .update(cx, |s, cx| s.prepare_leave(&path, false, cx));
        self.pending_close = Some(cx.spawn_in(window, async move |this, cx| {
            let Ok(flushed_rev) = leave.await else {
                return;
            };
            let _ = this.update_in(cx, |s, window, cx| {
                if s.still_at(&path, flushed_rev, cx) && s.store.read(cx).is_clean(&path, cx) {
                    s.store
                        .update(cx, |st, cx| st.release_owner(&path, owner, cx));
                    window.remove_window();
                }
            });
        }));
        false
    }

    /// Flush all dirty open windows and the final session snapshot within a deadline, then revalidate and quit.
    pub fn request_quit(&mut self, cx: &mut Context<Self>) {
        if self.is_blocked(cx) {
            return;
        }
        let self_id = cx.entity_id();
        let mut paths = vec![self.path.clone()];
        for shell in live_other_shells(Some(self_id), cx) {
            let s = shell.read(cx);
            if s.is_blocked(cx) {
                return;
            }
            paths.push(s.path.clone());
        }
        let session = flush_session_with(
            Some(self.session_entry(cx)),
            Some(self_id),
            QUIT_FLUSH_DEADLINE,
            cx,
        );
        let all_clean = paths.iter().all(|p| self.store.read(cx).is_clean(p, cx));
        if all_clean && session.is_none() {
            cx.quit();
            return;
        }
        let flush = self
            .store
            .update(cx, |s, cx| s.flush_all(paths, QUIT_FLUSH_DEADLINE, cx));
        self.pending_close = Some(cx.spawn(async move |this, cx| {
            let Ok(flushed) = flush.await else { return };
            if let Some(sess) = session {
                sess.await;
            }
            let by_path: HashMap<_, _> = flushed.into_iter().collect();
            let _ = this.update(cx, |s, cx| {
                if !s.can_quit_with(&by_path, cx) {
                    return;
                }
                for other in live_other_shells(Some(self_id), cx) {
                    if !other.read(cx).can_quit_with(&by_path, cx) {
                        return;
                    }
                }
                cx.quit();
            });
        }));
    }

    fn can_quit_with(&self, flushed: &HashMap<CanonicalPath, u64>, cx: &App) -> bool {
        !self.is_blocked(cx)
            && self.store.read(cx).is_clean(&self.path, cx)
            && flushed.get(&self.path) == Some(&self.page_rev(cx))
    }
}

#[allow(clippy::too_many_arguments)]
fn install_page(
    index: &Entity<NotebookIndex>,
    store: &Entity<DocumentStore>,
    owner: EntityId,
    path: &CanonicalPath,
    base_hash: Option<ContentHash>,
    page: &Entity<TextPage>,
    caret: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) -> Result<(), EntityId> {
    let (doc, rev) = {
        let note = &page.read(cx).editor.note;
        (note.doc().clone(), note.revision())
    };
    let reader = page_reader(page);
    store.update(cx, |s, cx| {
        s.register(path.clone(), Some(owner), base_hash, rev, reader, cx)
    })?;
    index.update(cx, |idx, cx| idx.update_from_doc(path, &doc, cx));
    let snap = index.read(cx).snapshot();
    page.update(cx, |p, cx| {
        offer(p, &snap, path.as_path(), cx);
        if let Some(at) = caret {
            let len = p.text().len();
            p.set_caret(p.text().floor_char_boundary(at.min(len)), cx);
        }
    });
    window.focus(&gpui::Focusable::focus_handle(page, cx), cx);
    Ok(())
}

pub(super) fn find(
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
