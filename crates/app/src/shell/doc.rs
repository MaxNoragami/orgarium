//! Shell page lifecycle, store/index event handling, saving, and close/quit flushing.
use super::registry::{
    acquire_notebook, collect_session, enqueue_session, flush_session_with, live_other_shells,
    register_shell, store as global_store,
};
use super::reload::remap_caret;
use super::{Arrival, Miss, Shell, header::Control};
use gpui::{App, AppContext, Context, Entity, Window};
use note_page::{NoteRef, PageEvent, TextPage};
use notebook::{Index, Place};
use runtime::{
    CanonicalPath, ContentHash, DiskState, DocumentStore, IndexEvent, Input, NoteReader, Notebook,
    Phase, SaveError, SessionEntry, StoreEvent,
};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const QUIT_FLUSH_DEADLINE: Duration = Duration::from_secs(2);

fn page_reader(page: &Entity<TextPage>) -> NoteReader {
    let rev_weak = page.downgrade();
    let snap_weak = page.downgrade();
    NoteReader::new(
        move |cx| {
            rev_weak
                .upgrade()
                .map(|p| p.read(cx).editor.note.revision())
        },
        move |cx| {
            snap_weak.upgrade().map(|p| {
                let p = p.read(cx);
                (p.editor.note.revision(), p.text().to_owned())
            })
        },
    )
}

fn disk_base(text: &str, hash: Option<ContentHash>) -> DiskState {
    match hash {
        Some(hash) => DiskState::Present {
            text: Arc::from(text),
            hash,
        },
        None => DiskState::Missing,
    }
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
        let notebook = acquire_notebook(notebook::root_for(path.as_path()), cx);
        let base = disk_base(&text, base_hash);
        let page = Self::new_page(text, cx);
        let owner = cx.entity_id();
        let rev = page.read(cx).editor.note.revision();
        let reader = page_reader(&page);
        let _ = store.update(cx, |s, cx| {
            s.register(path.clone(), Some(owner), base, rev, reader, cx)
        });
        finish_page(&notebook, &path, &page, caret, window, cx);
        let events = cx.subscribe_in(&page, window, Self::on_page);
        let store_events = cx.subscribe_in(&store, window, Self::on_store);
        let notebook_events = cx.subscribe(&notebook, Self::on_index);
        register_shell(window.window_handle(), cx.entity().downgrade(), cx);
        Self {
            path,
            page,
            store,
            error: None,
            pending_nav: None,
            pending_close: None,
            notebook,
            history: Default::default(),
            controls: Control::ALL.iter().map(|_| cx.focus_handle()).collect(),
            _events: events,
            _store_events: store_events,
            _notebook_events: notebook_events,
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
                self.store
                    .update(cx, |s, cx| s.send(&path, Input::Edited { rev }, cx));
            }
            PageEvent::Open(target) => self.follow(target, window, cx),
            PageEvent::OverlayChanged(open) => {
                let (path, leased) = (self.path.clone(), *open);
                self.store.update(cx, |s, cx| {
                    s.send(&path, Input::LeaseChanged { leased }, cx)
                });
            }
        }
    }

    fn on_store(
        &mut self,
        _: &Entity<DocumentStore>,
        event: &StoreEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            StoreEvent::Saved { path, text, .. } if *path == self.path => {
                self.notebook
                    .update(cx, |nb, cx| nb.update_from_text(path, text, cx));
                self.error = None;
                self.save_session(cx);
                cx.notify();
            }
            StoreEvent::Reload {
                path, text, epoch, ..
            } if *path == self.path => {
                let st = self.store.read(cx).state(&self.path);
                if st.is_none_or(|s| s.epoch != *epoch || s.leased) {
                    return;
                }
                self.apply_reload(text, window, cx);
            }
            StoreEvent::PhaseChanged { path, phase } if *path == self.path => {
                self.error = match phase {
                    Phase::Synced | Phase::Dirty => None,
                    Phase::Conflict(DiskState::Present { .. }) => {
                        Some(SaveError::Conflict.to_string())
                    }
                    Phase::Conflict(DiskState::Missing) => Some("File was deleted on disk".into()),
                    Phase::Error(msg) => Some(msg.clone()),
                };
                cx.notify();
            }
            _ => {}
        }
    }

    fn on_index(&mut self, _: Entity<Notebook>, event: &IndexEvent, cx: &mut Context<Self>) {
        let IndexEvent::Updated(snap) = event;
        let path = self.path.as_path();
        self.page.update(cx, |page, cx| offer(page, snap, path, cx));
    }

    fn apply_reload(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (old_text, old_caret) = {
            let page = self.page.read(cx);
            (page.text().to_owned(), page.editor.sel.head)
        };
        let caret = remap_caret(&old_text, old_caret, text);
        let page = Self::new_page(text.to_owned(), cx);
        let (owner, path) = (cx.entity_id(), self.path.clone());
        let reader = page_reader(&page);
        self.store
            .update(cx, |s, _| s.rebind_reader(&path, owner, reader));
        finish_page(&self.notebook, &path, &page, Some(caret), window, cx);
        self._events = cx.subscribe_in(&page, window, Self::on_page);
        self.page = page;
        self.error = None;
        self.save_session(cx);
        cx.notify();
    }

    /// Conflict action: discard un-flushed local edits and load the disk version.
    pub(super) fn reload_from_disk(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone();
        self.store
            .update(cx, |s, cx| s.send(&path, Input::ReloadRequested, cx));
    }

    /// Conflict action: overwrite disk unconditionally with the local buffer.
    pub(super) fn keep_mine(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone();
        self.store
            .update(cx, |s, cx| s.force_save(&path, cx))
            .detach();
    }

    pub(super) fn is_conflict(&self, cx: &App) -> bool {
        matches!(
            self.store.read(cx).state(&self.path).map(|s| &s.phase),
            Some(Phase::Conflict(_))
        )
    }

    pub(super) fn page_rev(&self, cx: &App) -> u64 {
        self.page.read(cx).editor.note.revision()
    }

    /// True if this shell is still on `path` at `rev` with no active lease.
    pub(super) fn still_at(&self, path: &CanonicalPath, rev: u64, cx: &App) -> bool {
        self.path == *path && self.page_rev(cx) == rev && !self.store.read(cx).is_leased(&self.path)
    }

    fn sync_notebook(&mut self, path: &CanonicalPath, cx: &mut Context<Self>) {
        let new_root = notebook::root_for(path.as_path());
        if self.notebook.read(cx).root(cx) == new_root.as_path() {
            return;
        }
        let notebook = acquire_notebook(new_root, cx);
        self._notebook_events = cx.subscribe(&notebook, Self::on_index);
        self.notebook = notebook;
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
        if self.store.read(cx).is_leased(&self.path) {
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
        let base = disk_base(&text, Some(hash));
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
        self.sync_notebook(&path, cx);
        let rev = page.read(cx).editor.note.revision();
        let reader = page_reader(&page);
        if self
            .store
            .update(cx, |s, cx| {
                s.register(path.clone(), Some(owner), base, rev, reader, cx)
            })
            .is_err()
        {
            return Err(Miss::AlreadyOpen);
        }
        finish_page(&self.notebook, &path, &page, at, window, cx);
        if old_path != path {
            self.store
                .update(cx, |s, cx| s.release_owner(&old_path, owner, cx));
        }
        self._events = cx.subscribe_in(&page, window, Self::on_page);
        self.page = page;
        self.path = path;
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
        if self.store.read(cx).is_leased(&self.path) {
            return false;
        }
        let owner = cx.entity_id();
        let path = self.path.clone();
        if self.store.read(cx).is_clean(&path, cx) {
            self.store
                .update(cx, |s, cx| s.release_owner(&path, owner, cx));
            enqueue_session(collect_session(None, Some(owner), cx), cx);
            return true;
        }
        let leave = self.store.update(cx, |s, cx| s.prepare_leave(&path, cx));
        self.pending_close = Some(cx.spawn_in(window, async move |this, cx| {
            let Ok(flushed_rev) = leave.await else {
                return;
            };
            let _ = this.update_in(cx, |s, window, cx| {
                if s.still_at(&path, flushed_rev, cx) && s.store.read(cx).is_clean(&path, cx) {
                    s.store
                        .update(cx, |st, cx| st.release_owner(&path, owner, cx));
                    enqueue_session(collect_session(None, Some(owner), cx), cx);
                    window.remove_window();
                }
            });
        }));
        false
    }

    /// Flush all dirty open windows within a deadline, then snapshot and flush the final session before quitting.
    pub fn request_quit(&mut self, cx: &mut Context<Self>) {
        if self.store.read(cx).is_leased(&self.path) {
            return;
        }
        let self_id = cx.entity_id();
        let mut paths = vec![self.path.clone()];
        for shell in live_other_shells(Some(self_id), cx) {
            let s = shell.read(cx);
            if s.store.read(cx).is_leased(&s.path) {
                return;
            }
            paths.push(s.path.clone());
        }
        let all_clean = paths.iter().all(|p| self.store.read(cx).is_clean(p, cx));
        if all_clean {
            let Some(sess) = flush_session_with(
                Some(self.session_entry(cx)),
                Some(self_id),
                QUIT_FLUSH_DEADLINE,
                cx,
            ) else {
                cx.quit();
                return;
            };
            self.pending_close = Some(cx.spawn(async move |_, cx| {
                sess.await;
                let _ = cx.update(|cx| cx.quit());
            }));
            return;
        }
        let flush = self
            .store
            .update(cx, |s, cx| s.flush_all(paths, QUIT_FLUSH_DEADLINE, cx));
        self.pending_close = Some(cx.spawn(async move |this, cx| {
            let Ok(flushed) = flush.await else { return };
            let by_path: HashMap<_, _> = flushed.into_iter().collect();
            let sess = this
                .update(cx, |s, cx| {
                    if !s.can_quit_with(&by_path, cx)
                        || live_other_shells(Some(self_id), cx)
                            .iter()
                            .any(|o| !o.read(cx).can_quit_with(&by_path, cx))
                    {
                        return None;
                    }
                    Some(flush_session_with(
                        Some(s.session_entry(cx)),
                        Some(self_id),
                        QUIT_FLUSH_DEADLINE,
                        cx,
                    ))
                })
                .ok()
                .flatten();
            let Some(sess) = sess else { return };
            if let Some(task) = sess {
                task.await;
            }
            let _ = cx.update(|cx| cx.quit());
        }));
    }

    fn can_quit_with(&self, flushed: &HashMap<CanonicalPath, u64>, cx: &App) -> bool {
        !self.store.read(cx).is_leased(&self.path)
            && self.store.read(cx).is_clean(&self.path, cx)
            && flushed.get(&self.path) == Some(&self.page_rev(cx))
    }
}

fn finish_page(
    notebook: &Entity<Notebook>,
    path: &CanonicalPath,
    page: &Entity<TextPage>,
    caret: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) {
    let doc = page.read(cx).editor.note.doc().clone();
    notebook.update(cx, |nb, cx| nb.update_from_doc(path, &doc, cx));
    let snap = notebook.read(cx).snapshot(cx);
    page.update(cx, |p, cx| {
        offer(p, &snap, path.as_path(), cx);
        if let Some(at) = caret {
            let len = p.text().len();
            p.set_caret(p.text().floor_char_boundary(at.min(len)), cx);
        }
    });
    window.focus(&gpui::Focusable::focus_handle(page, cx), cx);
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
