//! UI-thread document store with RAII leases and serialized per-note saving.
use crate::io::{
    ContentHash, IoPool, WriteCheck, WriterGate, atomic_write, compare_and_write, hash_bytes,
    read_existing,
};
use crate::path::CanonicalPath;
use gpui::{App, Context, EventEmitter, Task};
use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// Pause after the last edit before autosave writes the note.
pub const AUTOSAVE_DELAY: Duration = Duration::from_millis(500);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveStatus {
    Clean,
    Dirty,
    Saving,
    Conflict,
    Error(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveError {
    Conflict,
    Io(String),
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SaveError::Conflict => write!(f, "Not saved: file changed on disk"),
            SaveError::Io(e) => write!(f, "Not saved: {e}"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct FlushItem {
    pub path: CanonicalPath,
    pub rev: u64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LeaveError {
    Leased,
    Save(SaveError),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreEvent {
    Saved {
        path: CanonicalPath,
        rev: u64,
    },
    Conflict {
        path: CanonicalPath,
    },
    Error {
        path: CanonicalPath,
        message: String,
    },
}

/// RAII guard preventing a note from being replaced or reloaded while a draft is open.
pub struct Lease(Arc<AtomicUsize>);

impl Drop for Lease {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Release);
    }
}

struct OpenDoc {
    base_hash: Option<ContentHash>,
    rev: u64,
    saved_rev: u64,
    status: SaveStatus,
    leases: Arc<AtomicUsize>,
    in_flight: Option<u64>,
    pending_write: Option<(u64, String)>,
    debounce: Option<Task<()>>,
    write_task: Option<Task<()>>,
    waiters: Vec<(u64, async_channel::Sender<Result<(), SaveError>>)>,
}

impl OpenDoc {
    fn new(base_hash: Option<ContentHash>, rev: u64) -> Self {
        Self {
            base_hash,
            rev,
            saved_rev: rev,
            status: SaveStatus::Clean,
            leases: Arc::new(AtomicUsize::new(0)),
            in_flight: None,
            pending_write: None,
            debounce: None,
            write_task: None,
            waiters: Vec::new(),
        }
    }

    fn is_leased(&self) -> bool {
        self.leases.load(Ordering::Acquire) > 0
    }

    fn is_clean(&self) -> bool {
        self.rev == self.saved_rev && self.in_flight.is_none() && self.pending_write.is_none()
    }

    fn notify_waiters_up_to(&mut self, rev: u64) {
        self.waiters.retain(|(target, tx)| {
            if *target <= rev {
                let _ = tx.try_send(Ok(()));
                false
            } else {
                true
            }
        });
    }

    fn fail_waiters(&mut self, err: &SaveError) {
        for (_, tx) in self.waiters.drain(..) {
            let _ = tx.try_send(Err(err.clone()));
        }
    }
}

/// UI-thread owner of open note metadata, leases, and serialized per-note writers.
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

    /// Register an opened or freshly reloaded note, preserving any active leases on that path.
    pub fn register(&mut self, path: CanonicalPath, base_hash: Option<ContentHash>, rev: u64) {
        if let Some(doc) = self.docs.get_mut(&path) {
            doc.base_hash = base_hash;
            doc.rev = rev;
            doc.saved_rev = rev;
            doc.status = SaveStatus::Clean;
            doc.debounce = None;
            doc.pending_write = None;
        } else {
            self.docs.insert(path, OpenDoc::new(base_hash, rev));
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

    pub fn is_clean(&self, path: &CanonicalPath) -> bool {
        self.docs.get(path).is_none_or(OpenDoc::is_clean)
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
        doc.pending_write = None;
        doc.status = SaveStatus::Conflict;
        doc.fail_waiters(&SaveError::Conflict);
        cx.emit(StoreEvent::Conflict { path: path.clone() });
    }

    /// Record an edit with zero text copy; `read_text` runs once after the 500 ms debounce timer.
    pub fn mark_edited(
        &mut self,
        path: &CanonicalPath,
        rev: u64,
        read_text: impl FnOnce(&App) -> Option<(u64, String)> + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = self.docs.get_mut(path) else {
            return;
        };
        doc.rev = rev;
        if doc.status == SaveStatus::Conflict {
            return;
        }
        doc.status = SaveStatus::Dirty;
        let target = path.clone();
        doc.debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AUTOSAVE_DELAY).await;
            let _ = this.update(cx, |store, cx| {
                if let Some((snap_rev, text)) = read_text(cx) {
                    store.enqueue_write(&target, snap_rev, text, false, cx);
                }
            });
        }));
    }

    /// Flush `text` at `rev` immediately (Ctrl+S, navigation, or close), serialized per note.
    pub fn save_now(
        &mut self,
        path: &CanonicalPath,
        rev: u64,
        text: String,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), SaveError>> {
        self.write_and_wait(path, rev, text, false, cx)
    }

    /// Overwrite `path` on disk unconditionally after the user explicitly chooses "Keep mine".
    pub fn force_save(
        &mut self,
        path: &CanonicalPath,
        rev: u64,
        text: String,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), SaveError>> {
        self.write_and_wait(path, rev, text, true, cx)
    }

    /// Enforce leases and flush dirty changes before leaving or replacing `path`.
    pub fn prepare_leave(
        &mut self,
        path: &CanonicalPath,
        rev: u64,
        text: String,
        page_overlay: bool,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), LeaveError>> {
        if page_overlay || self.is_leased(path) {
            return Task::ready(Err(LeaveError::Leased));
        }
        let save = self.save_now(path, rev, text, cx);
        cx.spawn(async move |_, _| save.await.map_err(LeaveError::Save))
    }

    /// Flush all provided dirty notes concurrently within `deadline`.
    pub fn flush_all(
        &mut self,
        items: Vec<FlushItem>,
        deadline: Duration,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), SaveError>> {
        let tasks: Vec<_> = items
            .into_iter()
            .map(|i| self.save_now(&i.path, i.rev, i.text, cx))
            .collect();
        if tasks.is_empty() {
            return Task::ready(Ok(()));
        }
        let count = tasks.len();
        cx.spawn(async move |_, cx| {
            let (tx, rx) = async_channel::bounded(count + 1);
            let _waiters: Vec<_> = tasks
                .into_iter()
                .map(|t| {
                    let tx = tx.clone();
                    cx.spawn(async move |_| {
                        let _ = tx.send(Some(t.await)).await;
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
            let mut first_err = None;
            for _ in 0..count {
                match rx.recv().await {
                    Ok(Some(Ok(()))) => {}
                    Ok(Some(Err(e))) => {
                        first_err.get_or_insert(e);
                    }
                    Ok(None) | Err(_) => {
                        return Err(first_err
                            .unwrap_or_else(|| SaveError::Io("shutdown flush timed out".into())));
                    }
                }
            }
            first_err.map_or(Ok(()), Err)
        })
    }

    pub fn read_existing(
        &self,
        path: CanonicalPath,
        cx: &App,
    ) -> Task<io::Result<(String, ContentHash)>> {
        let (io, bg) = (self.io, cx.background_executor().clone());
        cx.spawn(async move |_| io.run(&bg, move || read_existing(&path)).await)
    }

    pub fn resolve_path(&self, path: PathBuf, cx: &App) -> Task<io::Result<CanonicalPath>> {
        let (io, bg) = (self.io, cx.background_executor().clone());
        cx.spawn(async move |_| io.run(&bg, move || CanonicalPath::resolve(&path)).await)
    }

    fn write_and_wait(
        &mut self,
        path: &CanonicalPath,
        rev: u64,
        text: String,
        force: bool,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), SaveError>> {
        let Some(doc) = self.docs.get_mut(path) else {
            return Task::ready(Ok(()));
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
            return Task::ready(Ok(()));
        }
        let (tx, rx) = async_channel::bounded(1);
        doc.waiters.push((rev, tx));
        self.enqueue_write(path, rev, text, force, cx);
        cx.spawn(async move |_, _| rx.recv().await.unwrap_or(Ok(())))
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
        if !force && doc.in_flight.is_some() {
            doc.pending_write = Some((rev, text));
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
                if let Some((next_rev, next_text)) = doc.pending_write.take() {
                    self.launch_write(path, next_rev, next_text, false, cx);
                } else {
                    doc.status = if doc.rev == doc.saved_rev {
                        SaveStatus::Clean
                    } else {
                        SaveStatus::Dirty
                    };
                }
            }
            Ok(WriteCheck::Conflict { .. }) => {
                doc.debounce = None;
                doc.pending_write = None;
                doc.status = SaveStatus::Conflict;
                doc.fail_waiters(&SaveError::Conflict);
                cx.emit(StoreEvent::Conflict { path });
            }
            Err(e) => {
                let err = SaveError::Io(e.to_string());
                doc.pending_write = None;
                doc.status = SaveStatus::Error(err.to_string());
                doc.fail_waiters(&err);
                cx.emit(StoreEvent::Error {
                    path,
                    message: err.to_string(),
                });
            }
        }
    }
}
