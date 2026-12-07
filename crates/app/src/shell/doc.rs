//! Shell page lifecycle, store/index event handling, saving, and close/quit flushing.
use super::history::Visit;
use super::registry::{
    Ask, acquire_notebook, caret_of, is_open_elsewhere, left, listed, opened, register_shell,
    save_or_ask, store as global_store,
};
use super::reload::remap_caret;
use super::{Arrival, Miss, Shell};
use gpui::{App, AppContext, Context, Entity, Task, Window};
use note_page::{NoteRef, PageEvent, TextPage};
use notebook::{Index, Place, Scope};
use runtime::{
    CanonicalPath, DiskState, DocumentStore, Input, NoteReader, Notebook, Phase, SaveError,
    StoreEvent,
};
use std::path::Path;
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

fn disk_text(base: &DiskState) -> String {
    match base {
        DiskState::Present { text, .. } => text.to_string(),
        DiskState::Missing => String::new(),
    }
}

/// Off-thread read result passed into `Shell::new` and `Shell::commit_open`.
pub(crate) struct LoadedNote {
    pub path: CanonicalPath,
    pub scope: Scope,
    pub base: DiskState,
}

/// Read `path` and find its notebook once off-thread.
pub(crate) fn load_note(
    path: CanonicalPath,
    require_existing: bool,
    cx: &mut App,
) -> Task<std::io::Result<LoadedNote>> {
    let listed = listed(cx);
    runtime::spawn_io(cx, move || {
        let base = if require_existing {
            runtime::read_existing(&path)?
        } else {
            // A note opened by a name with no file gets its file at once, empty, so its folder lists it as any other
            // note; where it cannot be made, it is made on the first save, or says why not.
            create_empty(path.as_path());
            runtime::read_note(&path)?
        };
        let scope = Scope::for_note(path.as_path(), &listed);
        Ok(LoadedNote { path, scope, base })
    })
}

/// Make an empty file at `path`, and its folders, unless something is there.
fn create_empty(path: &Path) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path);
}

impl Shell {
    /// Construct a shell for an already-read note and its notebook, optionally restoring `caret`.
    pub fn new(
        path: CanonicalPath,
        scope: Scope,
        base: DiskState,
        caret: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let store = global_store(cx);
        let notebook = acquire_notebook(scope, cx);
        let page = Self::new_page(disk_text(&base), cx);
        register_shell(window.window_handle(), cx.entity().downgrade(), cx);
        let mut shell = Self {
            path: path.clone(),
            _events: None,
            _store_events: cx.subscribe_in(&store, window, Self::on_store),
            _notebook_events: cx.subscribe(&notebook, Self::on_index),
            page: page.clone(),
            store,
            notebook,
            error: None,
            last_title: String::new(),
            pending_nav: None,
            pending_close: None,
        };
        shell.mount_page(page, path, Some(base), caret, false, window, cx);
        shell
    }

    /// Wire a freshly built `TextPage` into store, notebook index, caret, focus, subscriptions, and the recent notes.
    #[allow(clippy::too_many_arguments)]
    fn mount_page(
        &mut self,
        page: Entity<TextPage>,
        path: CanonicalPath,
        register_base: Option<DiskState>,
        caret: Option<usize>,
        notify: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.path != path {
            left(&self.path.clone(), self.caret(cx), cx);
        }
        let (reader, is_new) = (page_reader(&page), register_base.is_some());
        match register_base {
            Some(base) => {
                let rev = page.read(cx).editor.note.revision();
                self.store
                    .update(cx, |s, _| s.register(path.clone(), base, rev, reader));
            }
            None => self.store.update(cx, |s, _| s.rebind_reader(&path, reader)),
        }
        let doc = page.read(cx).editor.note.doc().clone();
        self.notebook
            .update(cx, |nb, cx| nb.update_from_doc(&path, &doc, cx));
        let snap = self.notebook.read(cx).snapshot();
        page.update(cx, |p, cx| {
            offer(p, &snap, path.as_path(), cx);
            if let Some(at) = caret {
                p.set_caret(p.text().floor_char_boundary(at.min(p.text().len())), cx);
            }
        });
        window.focus(&gpui::Focusable::focus_handle(&page, cx), cx);
        if self.path != path {
            let old = self.path.clone();
            self.store.update(cx, |s, cx| s.unregister(&old, cx));
        }
        self._events = Some(cx.subscribe_in(&page, window, Self::on_page));
        (self.page, self.path, self.error) = (page, path, None);
        self.last_title = self.title(cx);
        let (path, caret) = (self.path.clone(), self.caret(cx));
        if is_new {
            opened(&path, caret, cx);
        } else {
            left(&path, caret, cx);
        }
        if notify {
            cx.notify();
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
                self.send_store(Input::Edited { rev: *rev }, cx);
                self.sync_live_title(cx);
            }
            PageEvent::Open(target) => self.follow(target, window, cx),
            PageEvent::OverlayChanged(leased) => {
                self.send_store(Input::LeaseChanged { leased: *leased }, cx)
            }
        }
    }

    /// Update the notebook index immediately when a `#+title:` near the top of the note changes.
    fn sync_live_title(&mut self, cx: &mut Context<Self>) {
        let p = self.page.read(cx);
        let caret = p.editor.sel.head;
        let near_top = p.editor.note.block_holding(caret).is_none_or(|i| i < 16);
        if !near_top {
            return;
        }
        let doc = p.editor.note.doc();
        let now = notebook::title(doc, self.path.as_path());
        if now != self.last_title {
            self.last_title = now;
            let doc = doc.clone();
            let path = self.path.clone();
            self.notebook
                .update(cx, |nb, cx| _ = nb.update_from_doc(&path, &doc, cx));
            cx.notify();
        }
    }

    /// Rebind this open view when its file (or an ancestor folder) moves from `from` to `to`.
    pub(super) fn on_path_moved(&mut self, from: &Path, to: &Path, cx: &mut Context<Self>) {
        let Some(next) = notebook::remap_path(self.path.as_path(), from, to) else {
            return;
        };
        self.path = CanonicalPath::from_resolved(next);
        let scope = Scope::for_note(self.path.as_path(), &listed(cx));
        if *self.notebook.read(cx).scope() != scope {
            self.notebook = acquire_notebook(scope, cx);
            self._notebook_events = cx.subscribe(&self.notebook, Self::on_index);
        }
        self.last_title = self.title(cx);
        let snap = self.notebook.read(cx).snapshot();
        let path = self.path.as_path().to_path_buf();
        self.page.update(cx, |p, cx| offer(p, &snap, &path, cx));
        cx.notify();
    }

    fn on_store(
        &mut self,
        _: &Entity<DocumentStore>,
        event: &StoreEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            StoreEvent::Saved { path, .. } if *path == self.path => {
                self.error = None;
                left(&self.path.clone(), self.caret(cx), cx);
                cx.notify();
            }
            StoreEvent::Reload {
                path, text, epoch, ..
            } if *path == self.path => {
                let apply = self
                    .store
                    .read(cx)
                    .state(&self.path)
                    .filter(|s| s.epoch == *epoch)
                    .map(|s| s.leased);
                if let Some(was_leased) = apply {
                    self.apply_reload(text, window, cx);
                    if was_leased {
                        self.send_store(Input::LeaseChanged { leased: false }, cx);
                    }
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

    fn on_index(&mut self, _: Entity<Notebook>, snap: &Arc<Index>, cx: &mut Context<Self>) {
        let path = self.path.as_path();
        self.page.update(cx, |page, cx| offer(page, snap, path, cx));
    }

    fn apply_reload(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let caret = {
            let p = self.page.read(cx);
            remap_caret(p.text(), p.editor.sel.head, text)
        };
        let (page, path) = (Self::new_page(text.to_owned(), cx), self.path.clone());
        self.mount_page(page, path, None, Some(caret), true, window, cx);
    }

    pub(super) fn reload_from_disk(&mut self, cx: &mut Context<Self>) {
        self.send_store(Input::ReloadRequested, cx);
    }

    pub(super) fn keep_mine(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone();
        self.store
            .update(cx, |s, cx| s.flush_one(&path, true, false, cx))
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

    /// Whether this window may cleanly leave its current note (unleased and clean in the store).
    pub(super) fn can_leave(&self, cx: &App) -> bool {
        let store = self.store.read(cx);
        !store.is_leased(&self.path) && store.is_clean(&self.path, cx)
    }

    pub(super) fn still_at(&self, path: &CanonicalPath, rev: u64, cx: &App) -> bool {
        self.path == *path && self.page_rev(cx) == rev && self.can_leave(cx)
    }

    /// Single gate for swapping the active page; enforces clean-leave, single ownership, and index updates.
    pub(super) fn commit_open(
        &mut self,
        note: LoadedNote,
        arrival: Arrival,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), Miss> {
        let LoadedNote { path, scope, base } = note;
        if !self.can_leave(cx) {
            return Err(Miss::CannotLeave);
        }
        if is_open_elsewhere(&path, Some(cx.entity_id()), cx) {
            return Err(Miss::AlreadyOpen);
        }
        let page = Self::new_page(disk_text(&base), cx);
        let at = match arrival {
            Arrival::Caret(at) => Some(at),
            Arrival::Id(id) => find(&page, path.as_path(), id.as_deref(), cx)
                .map_err(|e| {
                    self.fail(e, cx);
                    Miss::NoId
                })?
                .or_else(|| (path != self.path).then(|| caret_of(&path, cx)).flatten()),
        };
        if *self.notebook.read(cx).scope() != scope {
            self.notebook = acquire_notebook(scope, cx);
            self._notebook_events = cx.subscribe(&self.notebook, Self::on_index);
        }
        self.mount_page(page, path, Some(base), at, true, window, cx);
        Ok(())
    }

    /// Whether a menu, the picker, or the link field holds a draft on the note, and so the keys.
    pub(super) fn is_leased(&self, cx: &App) -> bool {
        self.store.read(cx).is_leased(&self.path)
    }

    /// Whether the note is being written to disk now.
    pub(super) fn is_saving(&self, cx: &App) -> bool {
        (self.store.read(cx).state(&self.path)).is_some_and(runtime::NoteState::is_saving)
    }

    pub(super) fn caret(&self, cx: &App) -> usize {
        self.page.read(cx).editor.sel.head
    }

    pub(super) fn fail(&mut self, error: String, cx: &mut Context<Self>) {
        self.error = Some(error);
        cx.notify();
    }

    /// Trigger an immediate off-thread save (Ctrl+S / Cmd+S).
    pub fn save_now(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone();
        self.store
            .update(cx, |s, cx| s.flush_one(&path, false, false, cx))
            .detach();
    }

    fn finish_close(&mut self, path: &CanonicalPath, discard: bool, cx: &mut Context<Self>) {
        self.store.update(cx, |st, cx| {
            if discard {
                st.discard(path);
            } else {
                st.unregister(path, cx);
            }
        });
        left(path, self.caret(cx), cx);
    }

    /// Save the note and let it go, so the window can show something else. The caret it was left at, once done.
    pub(super) fn leave(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Option<Visit>> {
        let path = self.path.clone();
        if self.is_leased(cx) {
            return Task::ready(None);
        }
        let flush = self
            .store
            .update(cx, |s, cx| s.flush_one(&path, false, true, cx));
        cx.spawn_in(window, async move |this, cx| {
            let rev = match flush.await {
                Ok(rev) => rev,
                Err(SaveError::Leased) => return None,
                Err(e) => {
                    let failed = format!("{}: {e}", path.file_stem());
                    let _ = this.update(cx, |s, cx| s.fail(failed, cx));
                    return None;
                }
            };
            let left = this.update(cx, |s, cx| {
                s.still_at(&path, rev, cx).then(|| {
                    let here = s.here(cx);
                    s.finish_close(&path, false, cx);
                    here
                })
            });
            left.ok().flatten()
        })
    }

    /// Close this window: close overlays and save the note, asking in a dialog if it does not save. True if it closes now.
    pub fn request_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.page.update(cx, |p, cx| p.dismiss_overlays(window, cx));
        let path = self.path.clone();
        if self.store.read(cx).is_clean(&path, cx) {
            self.finish_close(&path, false, cx);
            return true;
        }
        self.pending_close = Some(cx.spawn_in(window, async move |this, cx| {
            let Some(unsaved) = save_or_ask(vec![path.clone()], Ask::Window, cx).await else {
                return;
            };
            let _ = this.update_in(cx, |s, window, cx| {
                s.finish_close(&path, !unsaved.is_empty(), cx);
                window.remove_window();
            });
        }));
        false
    }

    /// Quit through the shared app-level quit, as the window's Quit does.
    #[cfg(test)]
    pub fn request_quit(&mut self, cx: &mut Context<Self>) {
        cx.defer(super::registry::request_quit);
    }
}

pub(super) fn find(
    page: &Entity<TextPage>,
    path: &Path,
    id: Option<&str>,
    cx: &App,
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
