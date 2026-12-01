//! UI-thread document store driving per-note [`NoteState`] machines and off-thread file I/O.
mod doc;

pub use doc::{Lease, LeaveError, NoteReader, StoreEvent};

use crate::io::{ContentHash, IoPool, WriterGate, read_existing, read_note};
use crate::note_state::{DiskState, Effect, Input, IoOutcome, Phase, SaveError, SaveMode};
use crate::path::CanonicalPath;
use crate::watcher::WatchEvent;
use doc::{FlushStep, OpenDoc, run_read, run_write};
use gpui::{App, Context, EntityId, EventEmitter, Task};
use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

/// Pause after the last edit before autosave writes the note.
pub const AUTOSAVE_DELAY: Duration = Duration::from_millis(500);

/// UI-thread owner of open note state machines, leases, single-owner handles, and disk I/O tasks.
pub struct DocumentStore {
    io: IoPool,
    gate: Option<Arc<WriterGate>>,
    docs: BTreeMap<CanonicalPath, OpenDoc>,
    lease_tx: async_channel::Sender<CanonicalPath>,
    _lease_task: Task<()>,
}

impl EventEmitter<StoreEvent> for DocumentStore {}

impl DocumentStore {
    pub fn new(io: IoPool, cx: &mut Context<Self>) -> Self {
        let (lease_tx, lease_rx) = async_channel::unbounded();
        let lease_task = cx.spawn(async move |this, cx| {
            while let Ok(path) = lease_rx.recv().await {
                if this.update(cx, |s, cx| s.sync_lease(&path, cx)).is_err() {
                    return;
                }
            }
        });
        Self {
            io,
            gate: None,
            docs: BTreeMap::new(),
            lease_tx,
            _lease_task: lease_task,
        }
    }

    pub fn with_gate(mut self, gate: Arc<WriterGate>) -> Self {
        self.gate = Some(gate);
        self
    }

    pub fn io(&self) -> IoPool {
        self.io
    }

    /// Return the live owner entity of `path`, if an open window currently holds it.
    pub fn owner_of(&self, path: &CanonicalPath, cx: &App) -> Option<EntityId> {
        let doc = self.docs.get(path)?;
        doc.is_alive(cx).then_some(doc.owner).flatten()
    }

    /// Register or reopen `path` for `owner`; rejects a different live owner so dirty state is never wiped.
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
            if let Some(existing) = doc.owner
                && Some(existing) != owner
                && doc.is_alive(cx)
            {
                return Err(existing);
            }
            doc.owner = owner;
            doc.reader = Some(reader);
            doc.debounce = None;
            doc.io_task = None;
            doc.state.reset(base, rev);
        } else {
            self.docs
                .insert(path, OpenDoc::new(owner, reader, base, rev));
        }
        Ok(())
    }

    /// Swap the live page reader for `path` after a reload without resetting `NoteState`.
    pub fn rebind_reader(&mut self, path: &CanonicalPath, owner: EntityId, reader: NoteReader) {
        if let Some(doc) = self.docs.get_mut(path)
            && doc.owner == Some(owner)
        {
            doc.reader = Some(reader);
        }
    }

    /// Relinquish ownership of `path` after a window navigates away or closes.
    pub fn release_owner(&mut self, path: &CanonicalPath, owner: EntityId, cx: &App) {
        let remove = if let Some(doc) = self.docs.get_mut(path)
            && doc.owner == Some(owner)
        {
            doc.owner = None;
            doc.reader = None;
            doc.debounce = None;
            doc.is_clean(cx) && !doc.is_leased()
        } else {
            false
        };
        if remove {
            self.docs.remove(path);
        }
    }

    pub fn lease(&mut self, path: &CanonicalPath, cx: &mut Context<Self>) -> Option<Lease> {
        let count = {
            let doc = self.docs.get(path)?;
            Arc::clone(&doc.leases)
        };
        if count.fetch_add(1, Ordering::AcqRel) == 0 {
            self.apply_input(path, Input::LeaseChanged { leased: true }, cx);
        }
        Some(Lease {
            path: path.clone(),
            count,
            on_release: self.lease_tx.clone(),
        })
    }

    pub fn is_leased(&self, path: &CanonicalPath) -> bool {
        self.docs.get(path).is_some_and(OpenDoc::is_leased)
    }

    pub fn is_clean(&self, path: &CanonicalPath, cx: &App) -> bool {
        self.docs.get(path).is_none_or(|d| d.is_clean(cx))
    }

    pub fn is_saving(&self, path: &CanonicalPath) -> bool {
        self.docs.get(path).is_some_and(|d| d.state.is_saving())
    }

    pub fn phase(&self, path: &CanonicalPath) -> Option<&Phase> {
        self.docs.get(path).map(|d| d.state.phase())
    }

    pub fn epoch(&self, path: &CanonicalPath) -> Option<u64> {
        self.docs.get(path).map(|d| d.state.epoch())
    }

    pub fn base(&self, path: &CanonicalPath) -> Option<&DiskState> {
        self.docs.get(path).map(|d| d.state.base())
    }

    /// Record an edit with zero text copy; the live reader runs only when a write actually launches.
    pub fn mark_edited(&mut self, path: &CanonicalPath, rev: u64, cx: &mut Context<Self>) {
        self.apply_input(path, Input::Edited { rev }, cx);
    }

    /// Route a coalesced folder watcher event into the affected open note state machines.
    pub fn notify_watch_event(&mut self, event: &WatchEvent, cx: &mut Context<Self>) {
        let targets: Vec<CanonicalPath> = match event {
            WatchEvent::Rescan => self.docs.keys().cloned().collect(),
            WatchEvent::Changed(paths) => paths
                .iter()
                .filter_map(|p| self.docs.get_key_value(p.as_path()).map(|(k, _)| k.clone()))
                .collect(),
        };
        for path in targets {
            self.apply_input(&path, Input::DiskChanged, cx);
        }
    }

    /// Request an explicit reload from disk (e.g. clicking "Reload" in the conflict banner).
    pub fn request_reload(&mut self, path: &CanonicalPath, cx: &mut Context<Self>) {
        self.apply_input(path, Input::ReloadRequested, cx);
    }

    /// Flush `path` from its live buffer until disk matches the latest revision.
    pub fn save_now(
        &mut self,
        path: &CanonicalPath,
        cx: &mut Context<Self>,
    ) -> Task<Result<u64, SaveError>> {
        self.flush_live(path.clone(), false, cx)
    }

    /// Overwrite `path` on disk unconditionally after the user explicitly chooses "Keep mine".
    pub fn force_save(
        &mut self,
        path: &CanonicalPath,
        cx: &mut Context<Self>,
    ) -> Task<Result<u64, SaveError>> {
        self.flush_live(path.clone(), true, cx)
    }

    /// Enforce leases and flush dirty changes from the live buffer before leaving or replacing `path`.
    pub fn prepare_leave(
        &mut self,
        path: &CanonicalPath,
        page_overlay: bool,
        cx: &mut Context<Self>,
    ) -> Task<Result<u64, LeaveError>> {
        if page_overlay || self.is_leased(path) {
            return Task::ready(Err(LeaveError::Leased));
        }
        let save = self.flush_live(path.clone(), false, cx);
        cx.spawn(async move |_, _| save.await.map_err(LeaveError::Save))
    }

    /// Flush all provided notes concurrently from their live buffers within `deadline`.
    pub fn flush_all(
        &mut self,
        paths: Vec<CanonicalPath>,
        deadline: Duration,
        cx: &mut Context<Self>,
    ) -> Task<Result<Vec<(CanonicalPath, u64)>, SaveError>> {
        let tasks: Vec<_> = paths
            .into_iter()
            .map(|p| {
                let task = self.flush_live(p.clone(), false, cx);
                (p, task)
            })
            .collect();
        if tasks.is_empty() {
            return Task::ready(Ok(Vec::new()));
        }
        let count = tasks.len();
        cx.spawn(async move |_, cx| {
            let (tx, rx) = async_channel::bounded(count + 1);
            let _waiters: Vec<_> = tasks
                .into_iter()
                .map(|(p, t)| {
                    let tx = tx.clone();
                    cx.spawn(async move |_| {
                        let _ = tx.send(Some(t.await.map(|rev| (p, rev)))).await;
                    })
                })
                .collect();
            let _timer = {
                let tx = tx.clone();
                cx.spawn(async move |cx| {
                    cx.background_executor().timer(deadline).await;
                    let _ = tx.send(None).await;
                })
            };
            let mut flushed = Vec::with_capacity(count);
            let mut first_err = None;
            for _ in 0..count {
                match rx.recv().await {
                    Ok(Some(Ok(pair))) => flushed.push(pair),
                    Ok(Some(Err(e))) => {
                        first_err.get_or_insert(e);
                    }
                    Ok(None) | Err(_) => {
                        return Err(first_err
                            .unwrap_or_else(|| SaveError::Io("shutdown flush timed out".into())));
                    }
                }
            }
            first_err.map_or(Ok(flushed), Err)
        })
    }

    pub fn read_note(
        &self,
        path: CanonicalPath,
        cx: &App,
    ) -> Task<io::Result<Option<(String, ContentHash)>>> {
        self.io.spawn(cx, move || read_note(&path))
    }

    pub fn read_existing(
        &self,
        path: CanonicalPath,
        cx: &App,
    ) -> Task<io::Result<(String, ContentHash)>> {
        self.io.spawn(cx, move || read_existing(&path))
    }

    pub fn resolve_path(&self, path: PathBuf, cx: &App) -> Task<io::Result<CanonicalPath>> {
        self.io.spawn(cx, move || CanonicalPath::resolve(&path))
    }

    fn sync_lease(&mut self, path: &CanonicalPath, cx: &mut Context<Self>) {
        let leased = self
            .docs
            .get(path)
            .is_some_and(|d| d.leases.load(Ordering::Acquire) > 0);
        self.apply_input(path, Input::LeaseChanged { leased }, cx);
    }

    fn flush_live(
        &mut self,
        path: CanonicalPath,
        force: bool,
        cx: &mut Context<Self>,
    ) -> Task<Result<u64, SaveError>> {
        let first = self.step_flush(&path, force, cx);
        cx.spawn(async move |this, cx| {
            let mut next = first;
            loop {
                match next {
                    FlushStep::Done(rev) => return Ok(rev),
                    FlushStep::Wait(rev, rx) => {
                        rx.recv().await.unwrap_or(Ok(()))?;
                        let check = this.update(cx, |s, cx| {
                            let Some(doc) = s.docs.get(&path) else {
                                return FlushStep::Done(rev);
                            };
                            if doc.is_clean(cx) {
                                FlushStep::Done(doc.state.saved_rev())
                            } else {
                                s.step_flush(&path, false, cx)
                            }
                        });
                        match check {
                            Ok(step) => next = step,
                            Err(_) => return Ok(rev),
                        }
                    }
                }
            }
        })
    }

    fn step_flush(
        &mut self,
        path: &CanonicalPath,
        force: bool,
        cx: &mut Context<Self>,
    ) -> FlushStep {
        let Some(doc) = self.docs.get_mut(path) else {
            return FlushStep::Done(0);
        };
        let Some(rev) = doc.live_rev(cx) else {
            return FlushStep::Done(doc.state.saved_rev());
        };
        let rev = rev.max(doc.state.live_rev());
        let (tx, rx) = async_channel::bounded(1);
        doc.waiters.push((rev, force, tx));
        self.apply_input(path, Input::Flush { rev, force }, cx);
        FlushStep::Wait(rev, rx)
    }

    fn apply_input(&mut self, path: &CanonicalPath, input: Input, cx: &mut Context<Self>) {
        let Some(doc) = self.docs.get_mut(path) else {
            return;
        };
        let effects = doc.state.apply(input);
        self.drive_effects(path, effects, cx);
    }

    fn drive_effects(
        &mut self,
        path: &CanonicalPath,
        effects: Vec<Effect>,
        cx: &mut Context<Self>,
    ) {
        for effect in effects {
            match effect {
                Effect::ArmDebounce => self.arm_debounce(path, cx),
                Effect::CancelDebounce => {
                    if let Some(doc) = self.docs.get_mut(path) {
                        doc.debounce = None;
                    }
                }
                Effect::StartWrite {
                    op_id,
                    expected_base,
                    mode,
                } => self.start_write(path, op_id, expected_base, mode, cx),
                Effect::StartRead { op_id } => self.start_read(path, op_id, cx),
                Effect::ApplyReload { text, hash, epoch } => {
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
                    if let Some(doc) = self.docs.get_mut(path) {
                        doc.notify_waiters_up_to(up_to_rev);
                    }
                }
                Effect::FailWaiters {
                    err,
                    include_forced,
                } => {
                    if let Some(doc) = self.docs.get_mut(path) {
                        doc.fail_waiters(&err, include_forced);
                    }
                }
                Effect::NotifyPhase => {
                    if let Some(phase) = self.docs.get(path).map(|d| d.state.phase().clone()) {
                        cx.emit(StoreEvent::PhaseChanged {
                            path: path.clone(),
                            phase,
                        });
                    }
                }
            }
        }
    }

    fn arm_debounce(&mut self, path: &CanonicalPath, cx: &mut Context<Self>) {
        let target = path.clone();
        let Some(doc) = self.docs.get_mut(path) else {
            return;
        };
        doc.debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AUTOSAVE_DELAY).await;
            let _ = this.update(cx, |s, cx| {
                s.apply_input(&target, Input::DebounceFired, cx);
            });
        }));
    }

    fn start_write(
        &mut self,
        path: &CanonicalPath,
        op_id: u64,
        expected_base: Option<ContentHash>,
        mode: SaveMode,
        cx: &mut Context<Self>,
    ) {
        let (io, gate) = (self.io, self.gate.clone());
        let snap = self.docs.get(path).and_then(|d| d.live_snapshot(cx));
        let Some((rev, text)) = snap else {
            self.apply_input(
                path,
                Input::IoDone {
                    op_id,
                    outcome: IoOutcome::Aborted,
                },
                cx,
            );
            return;
        };
        let Some(doc) = self.docs.get_mut(path) else {
            return;
        };
        let done_path = path.clone();
        let io_path = path.clone();
        doc.io_task = Some(cx.spawn(async move |this, cx| {
            if let Some(gate) = gate {
                gate.wait().await;
            }
            let bg = cx.background_executor().clone();
            let outcome = io
                .run(&bg, move || {
                    run_write(&io_path, expected_base, mode, rev, text)
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.apply_input(&done_path, Input::IoDone { op_id, outcome }, cx);
            });
        }));
    }

    fn start_read(&mut self, path: &CanonicalPath, op_id: u64, cx: &mut Context<Self>) {
        let io = self.io;
        let Some(doc) = self.docs.get_mut(path) else {
            return;
        };
        let (done_path, io_path) = (path.clone(), path.clone());
        doc.io_task = Some(cx.spawn(async move |this, cx| {
            let bg = cx.background_executor().clone();
            let outcome = io.run(&bg, move || run_read(&io_path)).await;
            let _ = this.update(cx, |s, cx| {
                s.apply_input(&done_path, Input::IoDone { op_id, outcome }, cx);
            });
        }));
    }
}
