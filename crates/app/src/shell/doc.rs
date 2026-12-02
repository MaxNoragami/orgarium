//! Shell page lifecycle, store/index event handling, saving, and close/quit flushing.
use super::registry::{
    acquire_notebook, collect_session, enqueue_session, register_shell, store as global_store,
};
use super::reload::remap_caret;
use super::{Arrival, Miss, Shell, header::Control};
use gpui::{App, AppContext, Context, Entity, Window};
use note_page::{NoteRef, PageEvent, TextPage};
use notebook::{Index, Place};
use runtime::{
    CanonicalPath, ContentHash, DiskState, DocumentStore, IndexEvent, Input, LeaveError,
    NoteReader, Notebook, Phase, SaveError, SessionEntry, StoreEvent,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn page_reader(page: &Entity<TextPage>) -> NoteReader {
    let (r, s) = (page.downgrade(), page.downgrade());
    NoteReader::new(
        move |cx| r.upgrade().map(|p| p.read(cx).editor.note.revision()),
        move |cx| {
            s.upgrade().map(|p| {
                let p = p.read(cx);
                (p.editor.note.revision(), p.text().to_owned())
            })
        },
    )
}

fn disk_base(text: &str, hash: Option<ContentHash>) -> DiskState {
    hash.map_or(DiskState::Missing, |hash| DiskState::Present {
        text: Arc::from(text),
        hash,
    })
}

/// Off-thread read result passed into `Shell::commit_open`.
pub(super) struct LoadedNote {
    pub path: CanonicalPath,
    pub root: PathBuf,
    pub text: String,
    pub hash: ContentHash,
}

impl Shell {
    /// Construct a shell for an already-read note and precomputed notebook root, optionally restoring `caret`.
    pub fn new(
        path: CanonicalPath,
        notebook_root: PathBuf,
        text: String,
        base_hash: Option<ContentHash>,
        caret: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let store = global_store(cx);
        let notebook = acquire_notebook(notebook_root, cx);
        let base = disk_base(&text, base_hash);
        let page = Self::new_page(text, cx);
        let (owner, rev, reader) = (
            cx.entity_id(),
            page.read(cx).editor.note.revision(),
            page_reader(&page),
        );
        let _ = store.update(cx, |s, cx| {
            s.register(path.clone(), Some(owner), base, rev, reader, cx)
        });
        finish_page(&notebook, &path, &page, caret, window, cx);
        register_shell(window.window_handle(), cx.entity().downgrade(), cx);
        Self {
            path,
            _events: cx.subscribe_in(&page, window, Self::on_page),
            _store_events: cx.subscribe_in(&store, window, Self::on_store),
            _notebook_events: cx.subscribe(&notebook, Self::on_index),
            page,
            store,
            notebook,
            error: None,
            pending_nav: None,
            pending_close: None,
            history: Default::default(),
            controls: Control::ALL.iter().map(|_| cx.focus_handle()).collect(),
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
            PageEvent::Changed(rev) => self.send_store(Input::Edited { rev: *rev }, cx),
            PageEvent::Open(target) => self.follow(target, window, cx),
            PageEvent::OverlayChanged(leased) => {
                self.send_store(Input::LeaseChanged { leased: *leased }, cx)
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
                if self
                    .store
                    .read(cx)
                    .state(&self.path)
                    .is_some_and(|s| s.epoch == *epoch && !s.leased)
                {
                    self.apply_reload(text, window, cx);
                }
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
        let caret = {
            let p = self.page.read(cx);
            remap_caret(p.text(), p.editor.sel.head, text)
        };
        let page = Self::new_page(text.to_owned(), cx);
        let (owner, path, reader) = (cx.entity_id(), self.path.clone(), page_reader(&page));
        self.store
            .update(cx, |s, _| s.rebind_reader(&path, owner, reader));
        finish_page(&self.notebook, &path, &page, Some(caret), window, cx);
        self._events = cx.subscribe_in(&page, window, Self::on_page);
        (self.page, self.error) = (page, None);
        self.save_session(cx);
        cx.notify();
    }

    pub(super) fn reload_from_disk(&mut self, cx: &mut Context<Self>) {
        self.send_store(Input::ReloadRequested, cx);
    }

    pub(super) fn keep_mine(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone();
        self.store
            .update(cx, |s, cx| s.force_save(&path, cx))
            .detach();
    }

    fn send_store(&self, input: Input, cx: &mut Context<Self>) {
        let p = self.path.clone();
        self.store.update(cx, |s, cx| s.send(&p, input, cx));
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

    pub(super) fn still_at(&self, path: &CanonicalPath, rev: u64, cx: &App) -> bool {
        self.path == *path && self.page_rev(cx) == rev && !self.store.read(cx).is_leased(&self.path)
    }

    /// Single gate for swapping the active page; enforces leases, single ownership, and index updates.
    pub(super) fn commit_open(
        &mut self,
        note: LoadedNote,
        arrival: Arrival,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), Miss> {
        let LoadedNote {
            path,
            root: notebook_root,
            text,
            hash,
        } = note;
        let owner = cx.entity_id();
        if self.store.read(cx).is_leased(&self.path) {
            return Err(Miss::Leased);
        }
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
            Arrival::Id(id) => find(&page, path.as_path(), id.as_deref(), cx).map_err(|e| {
                self.fail(e, cx);
                Miss::NoId
            })?,
        };
        if self.notebook.read(cx).root(cx) != notebook_root.as_path() {
            self.notebook = acquire_notebook(notebook_root, cx);
            self._notebook_events = cx.subscribe(&self.notebook, Self::on_index);
        }
        let (rev, reader) = (page.read(cx).editor.note.revision(), page_reader(&page));
        self.store
            .update(cx, |s, cx| {
                s.register(path.clone(), Some(owner), base, rev, reader, cx)
            })
            .map_err(|_| Miss::AlreadyOpen)?;
        finish_page(&self.notebook, &path, &page, at, window, cx);
        if self.path != path {
            let old = self.path.clone();
            self.store
                .update(cx, |s, cx| s.release_owner(&old, owner, cx));
        }
        self._events = cx.subscribe_in(&page, window, Self::on_page);
        (self.page, self.path, self.error) = (page, path, None);
        self.save_session(cx);
        cx.notify();
        Ok(())
    }

    pub(super) fn session_entry(&self, cx: &App) -> SessionEntry {
        SessionEntry {
            path: self.path.clone(),
            caret: self.page.read(cx).editor.sel.head,
        }
    }

    fn save_session(&self, cx: &mut Context<Self>) {
        enqueue_session(
            collect_session(Some(self.session_entry(cx)), Some(cx.entity_id()), cx),
            cx,
        );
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

    fn finish_close(
        &mut self,
        path: &CanonicalPath,
        owner: gpui::EntityId,
        cx: &mut Context<Self>,
    ) {
        self.store
            .update(cx, |st, cx| st.release_owner(path, owner, cx));
        enqueue_session(collect_session(None, Some(owner), cx), cx);
    }

    /// Close this window immediately if clean, or flush live changes asynchronously and surface any failure.
    pub fn request_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.store.read(cx).is_leased(&self.path) {
            return false;
        }
        let (owner, path) = (cx.entity_id(), self.path.clone());
        if self.store.read(cx).is_clean(&path, cx) {
            self.finish_close(&path, owner, cx);
            return true;
        }
        let leave = self.store.update(cx, |s, cx| s.prepare_leave(&path, cx));
        self.pending_close = Some(cx.spawn_in(window, async move |this, cx| {
            let rev = match leave.await {
                Ok(rev) => rev,
                Err(LeaveError::Leased) => return,
                Err(LeaveError::Save(e)) => {
                    let _ =
                        this.update(cx, |s, cx| s.fail(format!("{}: {e}", path.file_stem()), cx));
                    return;
                }
            };
            let _ = this.update_in(cx, |s, window, cx| {
                if s.still_at(&path, rev, cx) && s.store.read(cx).is_clean(&path, cx) {
                    s.finish_close(&path, owner, cx);
                    window.remove_window();
                } else {
                    s.fail(
                        format!("{}: changed while closing; try again", path.file_stem()),
                        cx,
                    );
                }
            });
        }));
        false
    }

    /// Flush all open windows and quit through the shared app-level quit coordinator.
    pub fn request_quit(&mut self, cx: &mut Context<Self>) {
        cx.defer(super::request_quit);
    }

    pub(super) fn can_quit_with(&self, flushed: &HashMap<CanonicalPath, u64>, cx: &App) -> bool {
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
            p.set_caret(p.text().floor_char_boundary(at.min(p.text().len())), cx);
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
    let Some(id) = id else { return Ok(None) };
    let note = &page.read(cx).editor.note;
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
        .map(|n| NoteRef {
            title: n.title.clone().into(),
            target: Index::target(n, from),
            detail: n
                .path
                .strip_prefix(snap.root())
                .unwrap_or(&n.path)
                .with_extension("")
                .display()
                .to_string()
                .into(),
        })
        .collect();
    page.set_notes(notes, cx);
    let (snap, from) = (Arc::clone(snap), from.to_path_buf());
    page.set_link_names(move |target| snap.title_of(target, &from), cx);
}
