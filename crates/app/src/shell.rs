//! Window shell: client-side frame, draggable header, and store-backed async saving.
#[cfg(test)]
mod alias_tests;
#[cfg(test)]
mod guard_tests;
pub mod header;
mod history;
#[cfg(test)]
mod nav_tests;
#[cfg(test)]
mod tests;
mod watch;

use gpui::{
    App, AppContext, Context, CursorStyle, Decorations, Entity, FocusHandle, Focusable, Global,
    HitboxBehavior, InteractiveElement, IntoElement, MouseButton, NavigationDirection,
    ParentElement, Pixels, Point, Render, ResizeEdge, Size, Styled, Subscription, Task, Window,
    actions, canvas, div, point, prelude::FluentBuilder, px,
};
use header::{Control, SwitchFocus};
use history::{History, Step};
use note_page::{NoteRef, PageEvent, TextPage, style};
use notebook::{Index, IndexSnapshot, Place};
use runtime::{
    CanonicalPath, ContentHash, DocumentStore, FolderWatcher, IndexEvent, IoPool, NotebookIndex,
    SaveError, StoreEvent,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;

actions!(app, [Quit, SaveNow, GoBack, GoForward]);

const FRAME: Pixels = px(8.);

/// Shared process-wide document store installed as a GPUI global.
pub struct Store(pub Entity<DocumentStore>);

impl Global for Store {}

/// Install the shared document store if not already configured (for example by tests).
pub fn init_store(cx: &mut App, io: IoPool) {
    if cx.try_global::<Store>().is_none() {
        let store = cx.new(|_| DocumentStore::new(io));
        cx.set_global(Store(store));
    }
}

pub struct Shell {
    pub(super) path: CanonicalPath,
    pub(super) page: Entity<TextPage>,
    pub(super) store: Entity<DocumentStore>,
    pub(super) error: Option<String>,
    pub(super) conflict: bool,
    pub(super) pending_nav: Option<Task<()>>,
    pending_close: Option<Task<()>>,
    pub(super) pending_reload: Option<(String, ContentHash)>,
    pub(super) pending_reload_task: Option<Task<()>>,
    pub(super) index: Entity<NotebookIndex>,
    _watcher: Option<Entity<FolderWatcher>>,
    /// Notes behind and ahead, with the caret to restore.
    pub(super) history: History,
    /// Focus of each header button, in `Control::ALL` order.
    controls: Vec<FocusHandle>,
    _events: Subscription,
    _store_events: Subscription,
    _index_events: Subscription,
    _watch_events: Option<Subscription>,
}

impl Shell {
    /// Open `path` in a new shell. Fails if the file exists but can't be read.
    pub fn open(
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> std::io::Result<Self> {
        let path = CanonicalPath::resolve(&path)?;
        let (text, base_hash) = match runtime::read_note(&path)? {
            Some((t, h)) => (t, Some(h)),
            None => (String::new(), None),
        };
        Ok(Self::build(path, text, base_hash, window, cx))
    }

    /// Fallback empty shell used only when a secondary window open fails and is immediately removed.
    pub fn open_empty(path: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let path = CanonicalPath::resolve(&path).unwrap_or_else(|_| {
            CanonicalPath::resolve(std::path::Path::new(".")).expect("current dir resolves")
        });
        Self::build(path, String::new(), None, window, cx)
    }

    fn build(
        path: CanonicalPath,
        text: String,
        base_hash: Option<ContentHash>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let store = cx.global::<Store>().0.clone();
        let io = store.read(cx).io();
        let root = notebook::root_for(path.as_path());
        let index = cx.new(|_| NotebookIndex::new(root.clone(), io));
        let snap = index.read(cx).snapshot();
        let page = Self::page(path.as_path(), text, &snap, cx);
        let doc = page.read(cx).editor.note.doc().clone();
        let rev = page.read(cx).editor.note.revision();
        index.update(cx, |idx, cx| idx.update_from_doc(&path, &doc, cx));
        let snap = index.read(cx).snapshot();
        page.update(cx, |p, cx| offer(p, &snap, path.as_path(), cx));
        store.update(cx, |s, _| s.register(path.clone(), base_hash, rev));
        window.focus(&page.focus_handle(cx), cx);
        let events = cx.subscribe_in(&page, window, Self::on_page);
        let store_events = cx.subscribe(&store, Self::on_store);
        let index_events = cx.subscribe(&index, Self::on_index);
        let (watcher, watch_events) = start_watcher(root, io, window, cx);
        index.update(cx, |idx, cx| idx.start_scan(cx));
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
            history: History::default(),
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
        window.focus(&page.focus_handle(cx), cx);
        self._events = cx.subscribe_in(&page, window, Self::on_page);
        self.page = page;
        self.path = path;
        self.conflict = false;
        self.pending_reload = None;
        self.error = None;
        cx.notify();
        Ok(())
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

    /// Quit the app immediately if clean, or flush dirty changes asynchronously and then quit.
    pub fn request_quit(&mut self, cx: &mut Context<Self>) {
        if self.is_blocked(cx) {
            return;
        }
        if self.store.read(cx).is_clean(&self.path) {
            cx.quit();
            return;
        }
        let (rev, text) = self.snapshot(cx);
        let path = self.path.clone();
        let leave = self
            .store
            .update(cx, |s, cx| s.prepare_leave(&path, rev, text, false, cx));
        self.pending_close = Some(cx.spawn(async move |_, cx| {
            if leave.await.is_ok() {
                cx.update(|cx| cx.quit());
            }
        }));
    }

    /// The file's name: the header shows where the note lives; its title is on the page.
    pub(super) fn name(&self) -> String {
        self.path.file_stem()
    }
}

fn resize_edge(p: Point<Pixels>, size: Size<Pixels>) -> Option<ResizeEdge> {
    let (l, r) = (p.x < FRAME, p.x > size.width - FRAME);
    let (t, b) = (p.y < FRAME, p.y > size.height - FRAME);
    Some(match (t, b, l, r) {
        (true, _, true, _) => ResizeEdge::TopLeft,
        (true, _, _, true) => ResizeEdge::TopRight,
        (_, true, true, _) => ResizeEdge::BottomLeft,
        (_, true, _, true) => ResizeEdge::BottomRight,
        (true, ..) => ResizeEdge::Top,
        (_, true, ..) => ResizeEdge::Bottom,
        (_, _, true, _) => ResizeEdge::Left,
        (_, _, _, true) => ResizeEdge::Right,
        _ => return None,
    })
}

fn cursor(edge: ResizeEdge) -> CursorStyle {
    match edge {
        ResizeEdge::Top | ResizeEdge::Bottom => CursorStyle::ResizeUpDown,
        ResizeEdge::Left | ResizeEdge::Right => CursorStyle::ResizeLeftRight,
        ResizeEdge::TopLeft | ResizeEdge::BottomRight => CursorStyle::ResizeUpLeftDownRight,
        ResizeEdge::TopRight | ResizeEdge::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.maybe_flush_deferred_reload(window, cx);
        let client = matches!(window.window_decorations(), Decorations::Client { .. });
        let body = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(style::paper())
            .when(client, |d| {
                d.border_1().border_color(style::faint()).rounded(px(10.))
            })
            .overflow_hidden()
            .child(self.header(cx))
            .child(div().flex_1().min_h_0().child(self.page.clone()));
        div()
            .key_context("App")
            .size_full()
            .on_action(cx.listener(|shell, _: &SaveNow, _, cx| {
                shell.save_now(cx);
            }))
            .on_action(cx.listener(|s, _: &GoBack, w, cx| s.step(Step::Back, w, cx)))
            .on_action(cx.listener(|s, _: &GoForward, w, cx| s.step(Step::Forward, w, cx)))
            .on_action(cx.listener(|s, _: &SwitchFocus, w, cx| s.switch_focus(w, cx)))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|s, _, w, cx| s.step(Step::Back, w, cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|s, _, w, cx| s.step(Step::Forward, w, cx)),
            )
            .on_action(cx.listener(|shell, _: &Quit, _, cx| {
                shell.request_quit(cx);
            }))
            .when(client, |d| {
                window.set_client_inset(FRAME);
                d.p(FRAME)
                    .child(
                        canvas(
                            |_, window, _| {
                                let size = window.window_bounds().get_bounds().size;
                                window.insert_hitbox(
                                    gpui::Bounds::new(point(px(0.), px(0.)), size),
                                    HitboxBehavior::Normal,
                                )
                            },
                            |_, hitbox, window, _| {
                                let size = window.window_bounds().get_bounds().size;
                                if let Some(edge) = resize_edge(window.mouse_position(), size) {
                                    window.set_cursor_style(cursor(edge), &hitbox);
                                }
                            },
                        )
                        .size_full()
                        .absolute(),
                    )
                    .on_mouse_down(MouseButton::Left, |e, window, _| {
                        let size = window.window_bounds().get_bounds().size;
                        if let Some(edge) = resize_edge(e.position, size) {
                            window.start_window_resize(edge);
                        }
                    })
            })
            .child(body)
    }
}

/// Start a real OS folder watcher in production; tests drive `handle_watch_event` deterministically.
fn start_watcher(
    root: PathBuf,
    io: IoPool,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> (Option<Entity<FolderWatcher>>, Option<Subscription>) {
    if io != IoPool::Blocking {
        return (None, None);
    }
    let Ok(watcher) = FolderWatcher::spawn(root, cx) else {
        return (None, None);
    };
    let sub = cx.subscribe_in(&watcher, window, Shell::on_watch);
    (Some(watcher), Some(sub))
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

/// Why a note did not open.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Miss {
    /// An overlay or lease holds a draft on the current note.
    Leased,
    /// It does not hold the ID the link names.
    NoId,
}

/// Where the caret goes in a note opened by navigation.
pub(super) enum Arrival {
    /// At the heading with this ID, or at the top for the note's own ID or none.
    Id(Option<String>),
    /// Back at a caret left earlier.
    Caret(usize),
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
