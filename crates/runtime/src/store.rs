//! Thin UI-thread effect driver for per-note [`NoteState`] machines and off-thread I/O.
use crate::io::{
    ContentHash, WriteCheck, atomic_write, compare_and_write, hash_bytes, read_note, unblock,
};
use crate::note_state::{
    DiskState, Effect, Input, IoOutcome, NoteState, Phase, SaveError, SaveMode,
};
use crate::path::CanonicalPath;
use crate::watcher::WatchEvent;
use gpui::{App, Context, EntityId, EventEmitter, Task};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

/// Pause after the last edit before autosave writes the note.
pub const AUTOSAVE_DELAY: Duration = Duration::from_millis(500);

type RevReader = Box<dyn Fn(&App) -> Option<u64>>;
type SnapshotReader = Box<dyn Fn(&App) -> Option<(u64, String)>>;
/// Result of flushing multiple open notes concurrently.
pub type FlushAllResult = Result<Vec<(CanonicalPath, u64)>, (CanonicalPath, SaveError)>;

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

/// Why leaving or replacing an open note failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LeaveError {
    Leased,
    Save(SaveError),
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

type Waiter = (u64, bool, async_channel::Sender<Result<(), SaveError>>);

struct OpenDoc {
    owner: Option<EntityId>,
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

    pub fn save_now(
        &mut self,
        path: &CanonicalPath,
        cx: &mut Context<Self>,
    ) -> Task<Result<u64, SaveError>> {
        self.flush(path.clone(), false, cx)
    }

    pub fn force_save(
        &mut self,
        path: &CanonicalPath,
        cx: &mut Context<Self>,
    ) -> Task<Result<u64, SaveError>> {
        self.flush(path.clone(), true, cx)
    }

    pub fn owner_of(&self, path: &CanonicalPath, cx: &App) -> Option<EntityId> {
        self.docs
            .get(path)
            .filter(|d| d.live_rev(cx).is_some())
            .and_then(|d| d.owner)
    }

    pub fn register(
        &mut self,
        path: CanonicalPath,
        owner: Option<EntityId>,
        base: DiskState,
        rev: u64,
        reader: NoteReader,
        cx: &App,
    ) -> Result<(), EntityId> {
        if let Some(doc) = self.docs.get_mut(&path) {
            if let Some(existing) = doc.owner.filter(|&e| Some(e) != owner)
                && doc.live_rev(cx).is_some()
            {
                return Err(existing);
            }
            (doc.owner, doc.reader, doc.debounce, doc.io_task) = (owner, Some(reader), None, None);
            doc.state.reset(base, rev);
        } else {
            self.docs.insert(
                path,
                OpenDoc {
                    owner,
                    reader: Some(reader),
                    state: NoteState::new(base, rev),
                    debounce: None,
                    io_task: None,
                    waiters: Vec::new(),
                },
            );
        }
        Ok(())
    }

    pub fn rebind_reader(&mut self, path: &CanonicalPath, owner: EntityId, reader: NoteReader) {
        if let Some(doc) = self.docs.get_mut(path)
            && doc.owner == Some(owner)
        {
            doc.reader = Some(reader);
        }
    }

    pub fn release_owner(&mut self, path: &CanonicalPath, owner: EntityId, cx: &App) {
        let remove = self.docs.get_mut(path).is_some_and(|d| {
            if d.owner != Some(owner) {
                return false;
            }
            (d.owner, d.reader, d.debounce) = (None, None, None);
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

    pub fn prepare_leave(
        &mut self,
        path: &CanonicalPath,
        cx: &mut Context<Self>,
    ) -> Task<Result<u64, LeaveError>> {
        if self.is_leased(path) {
            return Task::ready(Err(LeaveError::Leased));
        }
        let save = self.flush(path.clone(), false, cx);
        cx.spawn(async move |_, _| save.await.map_err(LeaveError::Save))
    }

    pub fn flush_all(
        &mut self,
        paths: Vec<CanonicalPath>,
        deadline: Duration,
        cx: &mut Context<Self>,
    ) -> Task<FlushAllResult> {
        let tasks: Vec<_> = paths
            .into_iter()
            .map(|p| (p.clone(), self.flush(p, false, cx)))
            .collect();
        cx.spawn(async move |_, cx| {
            let count = tasks.len();
            if count == 0 {
                return Ok(Vec::new());
            }
            let mut pending: Vec<_> = tasks.iter().map(|(p, _)| p.clone()).collect();
            let (tx, rx) = async_channel::bounded(count + 1);
            let _w: Vec<_> = tasks
                .into_iter()
                .map(|(p, t)| {
                    let tx = tx.clone();
                    cx.spawn(async move |_| {
                        let _ = tx.send(Some((p, t.await))).await;
                    })
                })
                .collect();
            let _t = cx.spawn(async move |cx| {
                cx.background_executor().timer(deadline).await;
                let _ = tx.send(None).await;
            });
            let (mut out, mut err) = (Vec::with_capacity(count), None);
            for _ in 0..count {
                match rx.recv().await {
                    Ok(Some((p, Ok(rev)))) => {
                        pending.retain(|x| x != &p);
                        out.push((p, rev));
                    }
                    Ok(Some((p, Err(e)))) => {
                        pending.retain(|x| x != &p);
                        _ = err.get_or_insert((p, e));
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

    fn flush(
        &mut self,
        path: CanonicalPath,
        force: bool,
        cx: &mut Context<Self>,
    ) -> Task<Result<u64, SaveError>> {
        let first = self.start_wait(&path, force, cx);
        cx.spawn(async move |this, cx| {
            let (mut cur, mut rev) = (first, 0);
            while let Some((r, rx)) = cur {
                rev = r;
                rx.recv().await.unwrap_or(Ok(()))?;
                let Ok((saved, next)) = this.update(cx, |s, cx| {
                    let saved = s.docs.get(&path).map_or(r, |d| d.state.saved_rev);
                    let next = (!s.is_clean(&path, cx))
                        .then(|| s.start_wait(&path, false, cx))
                        .flatten();
                    (saved, next)
                }) else {
                    return Ok(rev);
                };
                if next.is_none() {
                    return Ok(saved);
                }
                cur = next;
            }
            Ok(this
                .read_with(cx, |s, _| {
                    s.docs.get(&path).map_or(rev, |d| d.state.saved_rev)
                })
                .unwrap_or(rev))
        })
    }

    fn start_wait(
        &mut self,
        path: &CanonicalPath,
        force: bool,
        cx: &mut Context<Self>,
    ) -> Option<(u64, async_channel::Receiver<Result<(), SaveError>>)> {
        let doc = self.docs.get_mut(path)?;
        let rev = doc.live_rev(cx)?.max(doc.state.live_rev);
        let (tx, rx) = async_channel::bounded(1);
        doc.waiters.push((rev, force, tx));
        self.apply(path, Input::Flush { rev, force }, cx);
        Some((rev, rx))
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
                } => self.launch_write(path, op_id, expected_base, mode, cx),
                Effect::StartRead { op_id } => {
                    let p = path.clone();
                    self.spawn_io(
                        path,
                        op_id,
                        move || match read_note(&p) {
                            Ok(found) => IoOutcome::ReadOk(disk_state(found)),
                            Err(e) => IoOutcome::ReadError(e.to_string()),
                        },
                        cx,
                    );
                }
                Effect::ApplyReload { text, hash, epoch } => cx.emit(StoreEvent::Reload {
                    path: path.clone(),
                    text,
                    hash,
                    epoch,
                }),
                Effect::UpdateIndex { rev, text } => cx.emit(StoreEvent::Saved {
                    path: path.clone(),
                    rev,
                    text,
                }),
                Effect::ResolveWaiters { up_to_rev } => {
                    self.drain_waiters(path, |t, _| t <= up_to_rev, Ok(()))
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
        res: Result<(), SaveError>,
    ) {
        if let Some(d) = self.docs.get_mut(path) {
            d.waiters.retain(|(t, f, tx)| {
                if pred(*t, *f) {
                    let _ = tx.try_send(res.clone());
                    false
                } else {
                    true
                }
            });
        }
    }

    fn launch_write(
        &mut self,
        path: &CanonicalPath,
        op_id: u64,
        base: Option<ContentHash>,
        mode: SaveMode,
        cx: &mut Context<Self>,
    ) {
        let Some((rev, text)) = self
            .docs
            .get(path)
            .and_then(|d| (d.reader.as_ref()?.snapshot)(cx))
        else {
            return self.apply(
                path,
                Input::IoDone {
                    op_id,
                    outcome: IoOutcome::Aborted,
                },
                cx,
            );
        };
        let p = path.clone();
        self.spawn_io(
            path,
            op_id,
            move || disk_write(&p, base, mode, rev, text),
            cx,
        );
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

fn disk_state(found: Option<(String, ContentHash)>) -> DiskState {
    match found {
        Some((t, hash)) => DiskState::Present {
            text: Arc::from(t),
            hash,
        },
        None => DiskState::Missing,
    }
}

fn disk_write(
    path: &CanonicalPath,
    base: Option<ContentHash>,
    mode: SaveMode,
    rev: u64,
    text: String,
) -> IoOutcome {
    let res = match mode {
        SaveMode::Force => atomic_write(path.as_path(), text.as_bytes())
            .map(|()| WriteCheck::Written(hash_bytes(text.as_bytes()))),
        SaveMode::Normal => compare_and_write(path, base, &text),
    };
    match res {
        Ok(WriteCheck::Written(hash)) => IoOutcome::WriteOk {
            rev,
            hash,
            text: Arc::from(text),
        },
        Ok(WriteCheck::Conflict {
            disk_text,
            disk_hash,
        }) => IoOutcome::WriteConflict(disk_state(disk_text.zip(disk_hash))),
        Err(e) => IoOutcome::WriteError(e.to_string()),
    }
}
