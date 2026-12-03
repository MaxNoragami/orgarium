//! Process-wide globals: document store, shared per-notebook index/watcher, window routing, quit flush, and session persistence.
use super::{Arrival, Shell, doc::find};
use gpui::{AnyWindowHandle, App, AppContext, Entity, EntityId, Global, Task, WeakEntity};
use runtime::{CanonicalPath, DocumentStore, Notebook, SaveError, SessionEntry, SessionWriter};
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
    session: Option<SessionWriter>,
    quit_task: Option<Task<()>>,
    use_os_watcher: bool,
    #[cfg(test)]
    quit_count: usize,
}
impl Global for Notebooks {}

pub fn store(cx: &App) -> Entity<DocumentStore> {
    cx.global::<Store>().0.clone()
}

pub fn init_store(cx: &mut App) {
    init_runtime(
        cx,
        true,
        runtime::default_session_path().map(SessionWriter::new),
    );
}

pub(super) fn init_runtime(cx: &mut App, use_os_watcher: bool, session: Option<SessionWriter>) {
    if cx.try_global::<Store>().is_none() {
        let store = cx.new(|_| DocumentStore::new());
        cx.set_global(Store(store));
    }
    if cx.try_global::<Notebooks>().is_none() {
        cx.set_global(Notebooks {
            session,
            use_os_watcher,
            ..Default::default()
        });
    }
}

#[cfg(test)]
pub(super) fn set_session_writer_for_test(file: PathBuf, cx: &mut App) {
    if !cx.has_global::<Notebooks>() {
        cx.set_global(Notebooks::default());
    }
    cx.global_mut::<Notebooks>().session = Some(SessionWriter::new(file));
}

#[cfg(test)]
pub(super) fn quit_count_for_test(cx: &App) -> usize {
    cx.try_global::<Notebooks>().map_or(0, |n| n.quit_count)
}

pub(super) fn acquire_notebook(root: PathBuf, cx: &mut App) -> Entity<Notebook> {
    if let Some(existing) = cx
        .try_global::<Notebooks>()
        .and_then(|n| n.by_root.get(&root))
        .and_then(WeakEntity::upgrade)
    {
        return existing;
    }
    let source = if cx
        .try_global::<Notebooks>()
        .is_some_and(|n| n.use_os_watcher)
    {
        runtime::WatchSource::Os
    } else {
        runtime::WatchSource::Channel(async_channel::unbounded().1)
    };
    let notebook = Notebook::open(root.clone(), store(cx), source, cx);
    if cx.has_global::<Notebooks>() {
        let n = cx.global_mut::<Notebooks>();
        n.by_root.retain(|_, v| v.upgrade().is_some());
        n.by_root.insert(root, notebook.downgrade());
    }
    notebook
}

pub(super) fn register_shell(handle: AnyWindowHandle, weak: WeakEntity<Shell>, cx: &mut App) {
    if cx.has_global::<Notebooks>() {
        let n = cx.global_mut::<Notebooks>();
        n.shells.retain(|(_, w)| w.upgrade().is_some());
        n.shells.push((handle, weak));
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

pub fn focus_existing(path: &CanonicalPath, cx: &mut App) -> bool {
    focus_open_note(path, None, Arrival::Id(None), cx)
}

pub(super) fn is_open_elsewhere(path: &CanonicalPath, skip: Option<EntityId>, cx: &App) -> bool {
    live_shells(skip, cx)
        .into_iter()
        .any(|(_, s)| s.read(cx).path == *path)
}

pub(super) fn focus_open_note(
    path: &CanonicalPath,
    skip: Option<EntityId>,
    arrival: Arrival,
    cx: &mut App,
) -> bool {
    let Some(win) = live_shells(skip, cx)
        .into_iter()
        .find(|(_, s)| s.read(cx).path == *path)
        .and_then(|(h, _)| h.downcast::<Shell>())
    else {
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
                p.set_caret(p.text().floor_char_boundary(at.min(p.text().len())), cx);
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
    current
        .into_iter()
        .chain(
            live_shells(skip, cx)
                .into_iter()
                .map(|(_, s)| s.read(cx).session_entry(cx)),
        )
        .collect()
}

pub fn persist_session(cx: &mut App) {
    enqueue_session(collect_session(None, None, cx), cx);
}

pub(super) fn enqueue_session(entries: Vec<SessionEntry>, cx: &mut App) {
    let bg = cx.background_executor().clone();
    if cx.has_global::<Notebooks>()
        && let Some(w) = cx.global_mut::<Notebooks>().session.as_mut()
    {
        w.enqueue(entries, &bg);
    }
}

fn surface_on(path: &CanonicalPath, msg: String, cx: &mut App) {
    let shells = live_shells(None, cx);
    let target = shells
        .iter()
        .find(|(_, s)| s.read(cx).path == *path)
        .or_else(|| shells.first());
    if let Some((handle, _)) = target
        && let Some(win) = handle.downcast::<Shell>()
    {
        let _ = win.update(cx, |s, window, cx| {
            s.fail(msg, cx);
            window.activate_window();
        });
    }
}

fn flush_final_session(cx: &mut App) -> Option<Task<()>> {
    if !cx.has_global::<Notebooks>() {
        return None;
    }
    let entries = collect_session(None, None, cx);
    let bg = cx.background_executor().clone();
    let flush = cx
        .global_mut::<Notebooks>()
        .session
        .as_mut()?
        .flush(entries, &bg);
    Some(cx.spawn(async move |cx| {
        let (tx, rx) = async_channel::bounded(1);
        let done = tx.clone();
        let _wait = cx.spawn(async move |_| {
            flush.await;
            let _ = done.try_send(());
        });
        let _timer = cx.spawn(async move |cx| {
            cx.background_executor().timer(QUIT_FLUSH_DEADLINE).await;
            let _ = tx.try_send(());
        });
        let _ = rx.recv().await;
    }))
}

type LeaveResult = Result<HashMap<CanonicalPath, u64>, (CanonicalPath, SaveError, String)>;

/// Flush `paths` with lease enforcement and optional `deadline`, then verify target shells stayed clean.
pub(super) fn flush_for_leave(
    paths: Vec<CanonicalPath>,
    only: Option<EntityId>,
    verb: &'static str,
    deadline: Option<Duration>,
    cx: &mut App,
) -> Task<LeaveResult> {
    let flush = store(cx).update(cx, |s, cx| s.flush(paths, false, true, deadline, cx));
    cx.spawn(async move |cx| {
        let by_path: HashMap<_, _> = match flush.await {
            Ok(pairs) => pairs.into_iter().collect(),
            Err((p, err)) => {
                let msg = format!("{}: {err}", p.file_stem());
                return Err((p, err, msg));
            }
        };
        cx.update(|cx| {
            for (_, shell) in live_shells(None, cx) {
                if only.is_some_and(|id| id != shell.entity_id()) {
                    continue;
                }
                if !shell.read(cx).can_leave_with(&by_path, cx) {
                    let p = shell.read(cx).path.clone();
                    let msg = format!("{}: changed while {verb}; try again", p.file_stem());
                    return Err((p, SaveError::Conflict, msg));
                }
            }
            Ok(by_path)
        })
    })
}

fn finish_quit(cx: &mut App) {
    #[cfg(test)]
    if cx.has_global::<Notebooks>() {
        cx.global_mut::<Notebooks>().quit_count += 1;
    }
    cx.quit();
}

/// Flush all dirty open windows within a deadline, surface any blocker, then flush the final session and quit.
pub fn request_quit(cx: &mut App) {
    let shells = live_shells(None, cx);
    if shells.is_empty() {
        return finish_quit(cx);
    }
    let paths: Vec<_> = shells
        .iter()
        .map(|(_, s)| s.read(cx).path.clone())
        .collect();
    let st = store(cx);
    let has_session = cx
        .try_global::<Notebooks>()
        .is_some_and(|n| n.session.is_some());
    if !has_session
        && paths
            .iter()
            .all(|p| !st.read(cx).is_leased(p) && st.read(cx).is_clean(p, cx))
    {
        return finish_quit(cx);
    }
    let leave = flush_for_leave(paths, None, "quitting", Some(QUIT_FLUSH_DEADLINE), cx);
    let task = cx.spawn(async move |cx| match leave.await {
        Err((failed, _, msg)) => cx.update(|cx| surface_on(&failed, msg, cx)),
        Ok(flushed) => {
            if let Some(sess) = cx.update(flush_final_session) {
                sess.await;
            }
            cx.update(|cx| {
                for (_, shell) in live_shells(None, cx) {
                    if !shell.read(cx).can_leave_with(&flushed, cx) {
                        let p = shell.read(cx).path.clone();
                        let msg = format!("{}: changed while quitting; try again", p.file_stem());
                        return surface_on(&p, msg, cx);
                    }
                }
                finish_quit(cx);
            });
        }
    });
    if cx.has_global::<Notebooks>() {
        cx.global_mut::<Notebooks>().quit_task = Some(task);
    } else {
        task.detach();
    }
}
