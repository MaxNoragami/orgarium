//! Thin UI-thread effect driver for per-note [`NoteState`] machines and off-thread I/O.
use crate::io::{ContentHash, read_outcome, unblock, write_outcome};
use crate::note_state::{DiskState, Effect, Input, IoOutcome, NoteState, Phase, SaveError};
use crate::notebook::WatchEvent;
use crate::path::CanonicalPath;
use gpui::{App, Context, EventEmitter, Task};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

/// Pause after the last edit before autosave writes the note.
pub const AUTOSAVE_DELAY: Duration = Duration::from_millis(500);

type RevReader = Box<dyn Fn(&App) -> Option<u64>>;
type SnapshotReader = Box<dyn Fn(&App) -> Option<(u64, String)>>;
/// Result of flushing one or more open notes.
pub type FlushResult = Result<Vec<(CanonicalPath, u64)>, (CanonicalPath, SaveError)>;

/// Live buffer callbacks owned by [`DocumentStore`]; return `None` once the view is dropped.
pub struct NoteReader {
    rev: RevReader,
    snapshot: SnapshotReader,
}

impl NoteReader {
    pub fn new(
        rev: impl Fn(&App) -> Option<u64> + 'static,
        snapshot: impl Fn(&App) -> Option<(u64, String)> + 'static,
    ) -> Self {
        Self {
            rev: Box::new(rev),
            snapshot: Box::new(snapshot),
        }
    }
}

/// Events emitted by [`DocumentStore`] to open windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreEvent {
    Saved {
        path: CanonicalPath,
        rev: u64,
        text: Arc<str>,
    },
    Reload {
        path: CanonicalPath,
        text: Arc<str>,
        hash: ContentHash,
        epoch: u64,
    },
    PhaseChanged {
        path: CanonicalPath,
        phase: Phase,
    },
}

type Waiter = (
    u64,
    bool,
    async_channel::Sender<Option<(CanonicalPath, Result<u64, SaveError>)>>,
);

struct OpenDoc {
    reader: Option<NoteReader>,
    state: NoteState,
    debounce: Option<Task<()>>,
    io_task: Option<Task<()>>,
    waiters: Vec<Waiter>,
}

impl OpenDoc {
    fn live_rev(&self, cx: &App) -> Option<u64> {
        self.reader.as_ref().and_then(|r| (r.rev)(cx))
    }

    fn current_rev(&self, cx: &App) -> u64 {
        self.live_rev(cx)
            .unwrap_or(self.state.live_rev)
            .max(self.state.live_rev)
    }

    fn is_clean(&self, cx: &App) -> bool {
        self.state.is_clean() && self.live_rev(cx).is_none_or(|r| r <= self.state.saved_rev)
    }
}

/// UI-thread owner of open [`NoteState`] machines, driving timers, off-thread I/O, and events.
#[derive(Default)]
pub struct DocumentStore {
    docs: BTreeMap<CanonicalPath, OpenDoc>,
}

impl EventEmitter<StoreEvent> for DocumentStore {}

impl DocumentStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn state(&self, path: &CanonicalPath) -> Option<&NoteState> {
        self.docs.get(path).map(|d| &d.state)
    }

    pub fn is_leased(&self, path: &CanonicalPath) -> bool {
        self.state(path).is_some_and(|s| s.leased)
    }

    pub fn is_clean(&self, path: &CanonicalPath, cx: &App) -> bool {
        self.docs.get(path).is_none_or(|d| d.is_clean(cx))
    }

    pub fn send(&mut self, path: &CanonicalPath, input: Input, cx: &mut Context<Self>) {
        self.apply(path, input, cx);
    }

    pub fn register(&mut self, path: CanonicalPath, base: DiskState, rev: u64, reader: NoteReader) {
        if let Some(doc) = self.docs.get_mut(&path) {
            (doc.reader, doc.debounce, doc.io_task) = (Some(reader), None, None);
            doc.state.reset(base, rev);
        } else {
            self.docs.insert(
                path,
                OpenDoc {
                    reader: Some(reader),
                    state: NoteState::new(base, rev),
                    debounce: None,
                    io_task: None,
                    waiters: Vec::new(),
                },
            );
        }
    }

    pub fn rebind_reader(&mut self, path: &CanonicalPath, reader: NoteReader) {
        if let Some(doc) = self.docs.get_mut(path) {
            doc.reader = Some(reader);
        }
    }

    pub fn unregister(&mut self, path: &CanonicalPath, cx: &App) {
        let remove = self.docs.get_mut(path).is_some_and(|d| {
            (d.reader, d.debounce) = (None, None);
            d.is_clean(cx) && !d.state.leased
        });
        if remove {
            self.docs.remove(path);
        }
    }

    pub fn notify_watch_event(&mut self, event: &WatchEvent, cx: &mut Context<Self>) {
        let targets: Vec<_> = match event {
            WatchEvent::Rescan => self.docs.keys().cloned().collect(),
            WatchEvent::Changed(paths) => paths
                .iter()
                .filter_map(|p| self.docs.get_key_value(p.as_path()).map(|(k, _)| k.clone()))
                .collect(),
        };
        for path in targets {
            self.apply(&path, Input::DiskChanged, cx);
        }
    }

    /// Flush `path` (forcing overwrite if `force`, refusing if `check_lease` and leased).
    pub fn flush_one(
        &mut self,
        path: &CanonicalPath,
        force: bool,
        check_lease: bool,
        cx: &mut Context<Self>,
    ) -> Task<Result<u64, SaveError>> {
        let task = self.flush(vec![path.clone()], force, check_lease, None, cx);
        cx.spawn(async move |_, _| match task.await {
            Ok(pairs) => Ok(pairs.into_iter().next().map_or(0, |(_, r)| r)),
            Err((_, e)) => Err(e),
        })
    }

    /// Flush all listed notes concurrently, enforcing leases if `check_lease` and optional `deadline`.
    pub fn flush(
        &mut self,
        paths: Vec<CanonicalPath>,
        force: bool,
        check_lease: bool,
        deadline: Option<Duration>,
        cx: &mut Context<Self>,
    ) -> Task<FlushResult> {
        if check_lease && let Some(p) = paths.iter().find(|p| self.is_leased(p)) {
            return Task::ready(Err((p.clone(), SaveError::Leased)));
        }
        if paths.is_empty() {
            return Task::ready(Ok(Vec::new()));
        }
        let count = paths.len();
        let (tx, rx) = async_channel::unbounded();
        for path in &paths {
            self.enqueue_waiter(path, force, tx.clone(), cx);
        }
        let mut pending = paths;
        cx.spawn(async move |this, cx| {
            let _timer = deadline.map(|d| {
                let tx = tx.clone();
                cx.spawn(async move |cx| {
                    cx.background_executor().timer(d).await;
                    let _ = tx.send(None).await;
                })
            });
            let (mut out, mut err, mut remaining) = (Vec::with_capacity(count), None, count);
            while remaining > 0 {
                match rx.recv().await {
                    Ok(Some((p, Ok(rev)))) => {
                        let res = this.update(cx, |s, cx| {
                            let Some(d) = s.docs.get(&p) else {
                                return Ok(Some(rev));
                            };
                            if d.live_rev(cx).is_none() || d.is_clean(cx) {
                                return Ok(Some(d.state.saved_rev));
                            }
                            if check_lease && d.state.leased {
                                return Err(SaveError::Leased);
                            }
                            s.enqueue_waiter(&p, false, tx.clone(), cx);
                            Ok(None)
                        });
                        match res {
                            Ok(Ok(Some(saved))) => {
                                pending.retain(|x| x != &p);
                                out.push((p, saved));
                                remaining -= 1;
                            }
                            Ok(Ok(None)) => {}
                            Ok(Err(e)) => {
                                pending.retain(|x| x != &p);
                                _ = err.get_or_insert((p, e));
                                remaining -= 1;
                            }
                            Err(_) => {
                                pending.retain(|x| x != &p);
                                out.push((p, rev));
                                remaining -= 1;
                            }
                        }
                    }
                    Ok(Some((p, Err(e)))) => {
                        pending.retain(|x| x != &p);
                        _ = err.get_or_insert((p, e));
                        remaining -= 1;
                    }
                    _ => {
                        return Err(err.unwrap_or_else(|| {
                            (
                                pending.remove(0),
                                SaveError::Io("shutdown flush timed out".into()),
                            )
                        }));
                    }
                }
            }
            err.map_or(Ok(out), Err)
        })
    }

    fn enqueue_waiter(
        &mut self,
        path: &CanonicalPath,
        force: bool,
        tx: async_channel::Sender<Option<(CanonicalPath, Result<u64, SaveError>)>>,
        cx: &mut Context<Self>,
    ) {
        if let Some(doc) = self.docs.get_mut(path) {
            let rev = doc.current_rev(cx);
            doc.waiters.push((rev, force, tx));
            self.apply(path, Input::Flush { rev, force }, cx);
        } else {
            let _ = tx.try_send(Some((path.clone(), Ok(0))));
        }
    }

    fn apply(&mut self, path: &CanonicalPath, input: Input, cx: &mut Context<Self>) {
        let Some(doc) = self.docs.get_mut(path) else {
            return;
        };
        for effect in doc.state.apply(input) {
            match effect {
                Effect::ArmDebounce => {
                    if let Some(d) = self.docs.get_mut(path) {
                        let target = path.clone();
                        d.debounce = Some(cx.spawn(async move |this, cx| {
                            cx.background_executor().timer(AUTOSAVE_DELAY).await;
                            let _ =
                                this.update(cx, |s, cx| s.apply(&target, Input::DebounceFired, cx));
                        }));
                    }
                }
                Effect::CancelDebounce => {
                    if let Some(d) = self.docs.get_mut(path) {
                        d.debounce = None;
                    }
                }
                Effect::StartWrite {
                    op_id,
                    expected_base,
                    mode,
                } => {
                    let Some((rev, text)) = self
                        .docs
                        .get(path)
                        .and_then(|d| (d.reader.as_ref()?.snapshot)(cx))
                    else {
                        self.apply(
                            path,
                            Input::IoDone {
                                op_id,
                                outcome: IoOutcome::Aborted,
                            },
                            cx,
                        );
                        continue;
                    };
                    let p = path.clone();
                    self.spawn_io(
                        path,
                        op_id,
                        move || write_outcome(&p, expected_base, mode, rev, text),
                        cx,
                    );
                }
                Effect::StartRead { op_id } => {
                    let p = path.clone();
                    self.spawn_io(path, op_id, move || read_outcome(&p), cx);
                }
                Effect::ApplyReload { text, hash, epoch } => {
                    if let Some(d) = self.docs.get_mut(path) {
                        d.reader = None;
                    }
                    cx.emit(StoreEvent::Reload {
                        path: path.clone(),
                        text,
                        hash,
                        epoch,
                    });
                }
                Effect::UpdateIndex { rev, text } => {
                    cx.emit(StoreEvent::Saved {
                        path: path.clone(),
                        rev,
                        text,
                    });
                }
                Effect::ResolveWaiters { up_to_rev } => {
                    let saved = self.docs.get(path).map_or(0, |d| d.state.saved_rev);
                    self.drain_waiters(path, |t, _| t <= up_to_rev, Ok(saved));
                }
                Effect::FailWaiters {
                    err,
                    include_forced,
                } => self.drain_waiters(path, |_, f| include_forced || !f, Err(err)),
                Effect::NotifyPhase => {
                    if let Some(phase) = self.docs.get(path).map(|d| d.state.phase.clone()) {
                        cx.emit(StoreEvent::PhaseChanged {
                            path: path.clone(),
                            phase,
                        });
                    }
                }
            }
        }
    }

    fn drain_waiters(
        &mut self,
        path: &CanonicalPath,
        pred: impl Fn(u64, bool) -> bool,
        res: Result<u64, SaveError>,
    ) {
        if let Some(d) = self.docs.get_mut(path) {
            d.waiters.retain(|(t, f, tx)| {
                if pred(*t, *f) {
                    let _ = tx.try_send(Some((path.clone(), res.clone())));
                    false
                } else {
                    true
                }
            });
        }
    }

    fn spawn_io(
        &mut self,
        path: &CanonicalPath,
        op_id: u64,
        work: impl FnOnce() -> IoOutcome + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = self.docs.get_mut(path) else {
            return;
        };
        let done = path.clone();
        doc.io_task = Some(cx.spawn(async move |this, cx| {
            let outcome = unblock(&cx.background_executor().clone(), work).await;
            let _ = this.update(cx, |s, cx| {
                s.apply(&done, Input::IoDone { op_id, outcome }, cx)
            });
        }));
    }
}
