//! Process-wide globals: document store, shared per-notebook index/watcher, window routing, quit flush, and session persistence.
use super::{Arrival, Shell, doc::find};
use gpui::{AnyWindowHandle, App, AppContext, Entity, EntityId, Global, Task, WeakEntity};
use runtime::{CanonicalPath, DocumentStore, Notebook, SessionEntry, SessionWriter};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::time::Duration;

const QUIT_FLUSH_DEADLINE: Duration = Duration::from_secs(2);

struct Store(Entity<DocumentStore>);
impl Global for Store {}

#[derive(Default)]
struct Notebooks {
    by_root: BTreeMap<PathBuf, WeakEntity<Notebook>>,
    shells: Vec<(AnyWindowHandle, WeakEntity<Shell>)>,
    session: Option<Entity<SessionWriter>>,
    quit_task: Option<Task<()>>,
}

impl Global for Notebooks {}

/// Return the shared process-wide document store.
pub fn store(cx: &App) -> Entity<DocumentStore> {
    cx.global::<Store>().0.clone()
}

/// Install the shared document store, notebook registry, and serialized session writer.
pub fn init_store(cx: &mut App) {
    if cx.try_global::<Store>().is_none() {
        let store = cx.new(|_| DocumentStore::new());
        cx.set_global(Store(store));
    }
    if cx.try_global::<Notebooks>().is_none() {
        #[cfg(not(test))]
        let session =
            runtime::default_session_path().map(|file| cx.new(|_| SessionWriter::new(file)));
        #[cfg(test)]
        let session = None;
        cx.set_global(Notebooks {
            session,
            ..Default::default()
        });
    }
}

#[cfg(test)]
pub(super) fn set_session_writer_for_test(writer: Entity<SessionWriter>, cx: &mut App) {
    if !cx.has_global::<Notebooks>() {
        cx.set_global(Notebooks::default());
    }
    cx.global_mut::<Notebooks>().session = Some(writer);
}

pub(super) fn acquire_notebook(root: PathBuf, cx: &mut App) -> Entity<Notebook> {
    if let Some(existing) = cx
        .try_global::<Notebooks>()
        .and_then(|n| n.by_root.get(&root))
        .and_then(WeakEntity::upgrade)
    {
        return existing;
    }
    let st = store(cx);
    let notebook = Notebook::open(root.clone(), st, cx);
    if cx.has_global::<Notebooks>() {
        let notebooks = cx.global_mut::<Notebooks>();
        notebooks.by_root.retain(|_, v| v.upgrade().is_some());
        notebooks.by_root.insert(root, notebook.downgrade());
    }
    notebook
}

pub(super) fn register_shell(handle: AnyWindowHandle, weak: WeakEntity<Shell>, cx: &mut App) {
    if cx.has_global::<Notebooks>() {
        let notebooks = cx.global_mut::<Notebooks>();
        notebooks.shells.retain(|(_, w)| w.upgrade().is_some());
        notebooks.shells.push((handle, weak));
    }
}

fn live_shells(skip: Option<EntityId>, cx: &App) -> Vec<(AnyWindowHandle, Entity<Shell>)> {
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

/// Focus an existing window already owning `path` (used by IPC and startup open-or-focus).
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
    let handle = live_shells(None, cx)
        .into_iter()
        .find(|(_, e)| e.entity_id() == owner)
        .map(|(h, _)| h);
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
    for (_, shell) in live_shells(skip, cx) {
        entries.push(shell.read(cx).session_entry(cx));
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

fn surface_on(path: &CanonicalPath, msg: String, cx: &mut App) {
    for (handle, shell) in live_shells(None, cx) {
        if shell.read(cx).path == *path {
            if let Some(win) = handle.downcast::<Shell>() {
                let _ = win.update(cx, |s, window, cx| {
                    s.fail(msg.clone(), cx);
                    window.activate_window();
                });
            }
            return;
        }
    }
    if let Some((handle, _)) = live_shells(None, cx).into_iter().next()
        && let Some(win) = handle.downcast::<Shell>()
    {
        let _ = win.update(cx, |s, window, cx| {
            s.fail(msg, cx);
            window.activate_window();
        });
    }
}

fn flush_final_session(cx: &mut App) -> Option<Task<()>> {
    let writer = cx
        .try_global::<Notebooks>()
        .and_then(|n| n.session.clone())?;
    let entries = collect_session(None, None, cx);
    Some(writer.update(cx, |w, cx| w.flush(entries, QUIT_FLUSH_DEADLINE, cx)))
}

/// Flush all dirty open windows within a deadline, surface any blocker, then flush the final session and quit.
pub fn request_quit(cx: &mut App) {
    let shells = live_shells(None, cx);
    if shells.is_empty() {
        cx.quit();
        return;
    }
    let st = store(cx);
    let mut paths = Vec::with_capacity(shells.len());
    for (_, shell) in &shells {
        let path = shell.read(cx).path.clone();
        if st.read(cx).is_leased(&path) {
            surface_on(
                &path,
                format!("{}: close open overlay before quitting", path.file_stem()),
                cx,
            );
            return;
        }
        paths.push(path);
    }
    let all_clean = paths.iter().all(|p| st.read(cx).is_clean(p, cx));
    let task = if all_clean {
        let Some(sess) = flush_final_session(cx) else {
            cx.quit();
            return;
        };
        cx.spawn(async move |cx| {
            sess.await;
            let _ = cx.update(|cx| cx.quit());
        })
    } else {
        let flush = st.update(cx, |s, cx| s.flush_all(paths, QUIT_FLUSH_DEADLINE, cx));
        cx.spawn(async move |cx| match flush.await {
            Err((failed, err)) => {
                let msg = format!("{}: {err}", failed.file_stem());
                let _ = cx.update(|cx| surface_on(&failed, msg, cx));
            }
            Ok(flushed) => {
                let by_path: HashMap<_, _> = flushed.into_iter().collect();
                let ready = cx.update(|cx| {
                    for (_, shell) in live_shells(None, cx) {
                        if !shell.read(cx).can_quit_with(&by_path, cx) {
                            let path = shell.read(cx).path.clone();
                            surface_on(
                                &path,
                                format!("{}: changed while quitting; try again", path.file_stem()),
                                cx,
                            );
                            return None;
                        }
                    }
                    Some(flush_final_session(cx))
                });
                let Some(sess) = ready else { return };
                if let Some(task) = sess {
                    task.await;
                }
                let _ = cx.update(|cx| cx.quit());
            }
        })
    };
    if cx.has_global::<Notebooks>() {
        cx.global_mut::<Notebooks>().quit_task = Some(task);
    } else {
        task.detach();
    }
}
