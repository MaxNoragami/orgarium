//! UI-thread document store with single-owner enforcement, RAII leases, and serialized per-note saving.
mod doc;

pub use doc::{Lease, LeaveError, NoteReader, SaveError, SaveStatus, StoreEvent};

use crate::io::{
    ContentHash, IoPool, WriteCheck, WriterGate, atomic_write, compare_and_write, hash_bytes,
    read_existing, read_note,
};
use crate::path::CanonicalPath;
use doc::OpenDoc;
use gpui::{App, Context, EntityId, EventEmitter, Task};
use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

/// Pause after the last edit before autosave writes the note.
pub const AUTOSAVE_DELAY: Duration = Duration::from_millis(500);

/// UI-thread owner of open note metadata, leases, single-owner handles, and serialized per-note writers.
pub struct DocumentStore {
    io: IoPool,
    gate: Option<Arc<WriterGate>>,
    docs: BTreeMap<CanonicalPath, OpenDoc>,
}

impl EventEmitter<StoreEvent> for DocumentStore {}

impl DocumentStore {
    pub fn new(io: IoPool) -> Self {
        Self {
            io,
            gate: None,
            docs: BTreeMap::new(),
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

    /// Register or reload `path` for `owner`; rejects a different live owner so dirty state is never wiped.
    pub fn register(
        &mut self,
        path: CanonicalPath,
        owner: Option<EntityId>,
        base_hash: Option<ContentHash>,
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
            doc.base_hash = base_hash;
            doc.rev = rev;
            doc.saved_rev = rev;
            doc.status = SaveStatus::Clean;
            doc.debounce = None;
            doc.pending_write = None;
        } else {
            self.docs
                .insert(path, OpenDoc::new(owner, reader, base_hash, rev));
        }
        Ok(())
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

    pub fn lease(&self, path: &CanonicalPath) -> Option<Lease> {
        let doc = self.docs.get(path)?;
        doc.leases.fetch_add(1, Ordering::AcqRel);
        Some(Lease(Arc::clone(&doc.leases)))
    }

    pub fn is_leased(&self, path: &CanonicalPath) -> bool {
        self.docs.get(path).is_some_and(OpenDoc::is_leased)
    }

    pub fn is_clean(&self, path: &CanonicalPath, cx: &App) -> bool {
        self.docs.get(path).is_none_or(|d| d.is_clean(cx))
    }

    pub fn is_saving(&self, path: &CanonicalPath) -> bool {
        self.docs
            .get(path)
            .is_some_and(|d| d.in_flight.is_some() || d.pending_write.is_some())
    }

    pub fn status(&self, path: &CanonicalPath) -> Option<&SaveStatus> {
        self.docs.get(path).map(|d| &d.status)
    }

    pub fn base_hash(&self, path: &CanonicalPath) -> Option<ContentHash> {
        self.docs.get(path).and_then(|d| d.base_hash)
    }

    pub fn mark_conflict(&mut self, path: &CanonicalPath, cx: &mut Context<Self>) {
        let Some(doc) = self.docs.get_mut(path) else {
            return;
        };
        doc.debounce = None;
        if !doc.pending_write.as_ref().is_some_and(|p| p.2) {
            doc.pending_write = None;
        }
        doc.status = SaveStatus::Conflict;
        doc.fail_waiters(&SaveError::Conflict, false);
        cx.emit(StoreEvent::Conflict { path: path.clone() });
    }

    /// Record an edit with zero text copy; the registered live reader runs once after 500 ms.
    pub fn mark_edited(&mut self, path: &CanonicalPath, rev: u64, cx: &mut Context<Self>) {
        let Some(doc) = self.docs.get_mut(path) else {
            return;
        };
        doc.rev = doc.rev.max(rev);
        if doc.status == SaveStatus::Conflict {
            return;
        }
        doc.status = SaveStatus::Dirty;
        let target = path.clone();
        doc.debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AUTOSAVE_DELAY).await;
            let _ = this.update(cx, |store, cx| {
                let snap = store.docs.get(&target).and_then(|d| d.live_snapshot(cx));
                if let Some((snap_rev, text)) = snap {
                    store.enqueue_write(&target, snap_rev, text, false, cx);
                }
            });
        }));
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
                                FlushStep::Done(doc.saved_rev)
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
        let Some((rev, text)) = doc.live_snapshot(cx) else {
            return FlushStep::Done(doc.saved_rev);
        };
        doc.debounce = None;
        doc.rev = doc.rev.max(rev);
        if !force
            && (rev == doc.saved_rev || Some(hash_bytes(text.as_bytes())) == doc.base_hash)
            && doc.in_flight.is_none()
            && doc.pending_write.is_none()
        {
            doc.saved_rev = doc.rev;
            doc.status = SaveStatus::Clean;
            return FlushStep::Done(rev);
        }
        let (tx, rx) = async_channel::bounded(1);
        doc.waiters.push((rev, force, tx));
        self.enqueue_write(path, rev, text, force, cx);
        FlushStep::Wait(rev, rx)
    }

    fn enqueue_write(
        &mut self,
        path: &CanonicalPath,
        rev: u64,
        text: String,
        force: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = self.docs.get_mut(path) else {
            return;
        };
        if let Some(flight_rev) = doc.in_flight {
            if !force && rev <= flight_rev {
                return;
            }
            let prev_force = doc.pending_write.as_ref().is_some_and(|p| p.2);
            doc.pending_write = Some((rev, text, force || prev_force));
            return;
        }
        if !force && rev == doc.saved_rev && doc.status == SaveStatus::Clean {
            doc.notify_waiters_up_to(rev);
            return;
        }
        doc.pending_write = None;
        self.launch_write(path.clone(), rev, text, force, cx);
    }

    fn launch_write(
        &mut self,
        path: CanonicalPath,
        rev: u64,
        text: String,
        force: bool,
        cx: &mut Context<Self>,
    ) {
        let (io, gate) = (self.io, self.gate.clone());
        let Some(doc) = self.docs.get_mut(&path) else {
            return;
        };
        let expected_base = doc.base_hash;
        doc.in_flight = Some(rev);
        doc.status = SaveStatus::Saving;
        let done_path = path.clone();
        doc.write_task = Some(cx.spawn(async move |this, cx| {
            if let Some(gate) = gate {
                gate.wait().await;
            }
            let bg = cx.background_executor().clone();
            let res = io
                .run(&bg, move || {
                    if force {
                        atomic_write(path.as_path(), text.as_bytes())?;
                        Ok(WriteCheck::Written(hash_bytes(text.as_bytes())))
                    } else {
                        compare_and_write(&path, expected_base, &text)
                    }
                })
                .await;
            let _ = this.update(cx, |s, cx| s.finish_write(done_path, rev, res, cx));
        }));
    }

    fn finish_write(
        &mut self,
        path: CanonicalPath,
        rev: u64,
        result: io::Result<WriteCheck>,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = self.docs.get_mut(&path) else {
            return;
        };
        doc.in_flight = None;
        match result {
            Ok(WriteCheck::Written(new_hash)) => {
                doc.base_hash = Some(new_hash);
                doc.saved_rev = doc.saved_rev.max(rev);
                doc.notify_waiters_up_to(rev);
                cx.emit(StoreEvent::Saved {
                    path: path.clone(),
                    rev,
                });
                if let Some((next_rev, next_text, next_force)) = doc.pending_write.take() {
                    self.launch_write(path, next_rev, next_text, next_force, cx);
                } else {
                    doc.status = if doc.rev == doc.saved_rev {
                        SaveStatus::Clean
                    } else {
                        SaveStatus::Dirty
                    };
                }
            }
            Ok(WriteCheck::Conflict { .. }) => {
                self.fail_write(path, SaveError::Conflict, cx);
            }
            Err(e) => {
                self.fail_write(path, SaveError::Io(e.to_string()), cx);
            }
        }
    }

    fn fail_write(&mut self, path: CanonicalPath, err: SaveError, cx: &mut Context<Self>) {
        let Some(doc) = self.docs.get_mut(&path) else {
            return;
        };
        if matches!(err, SaveError::Conflict) {
            doc.debounce = None;
        }
        if let Some((next_rev, next_text, true)) = doc.pending_write.take() {
            doc.fail_waiters(&err, false);
            self.launch_write(path, next_rev, next_text, true, cx);
            return;
        }
        doc.pending_write = None;
        doc.fail_waiters(&err, true);
        match err {
            SaveError::Conflict => {
                doc.status = SaveStatus::Conflict;
                cx.emit(StoreEvent::Conflict { path });
            }
            SaveError::Io(message) => {
                doc.status = SaveStatus::Error(message.clone());
                cx.emit(StoreEvent::Error { path, message });
            }
        }
    }
}

enum FlushStep {
    Done(u64),
    Wait(u64, async_channel::Receiver<Result<(), SaveError>>),
}
