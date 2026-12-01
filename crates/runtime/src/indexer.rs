//! Background notebook indexer publishing immutable `Arc<IndexSnapshot>` batches.
use crate::cancel::{CancelFlag, CancelGuard};
use crate::io::{IoPool, WriterGate};
use crate::path::CanonicalPath;
use crate::watcher::{FolderWatcher, WatchEvent};
use gpui::{Context, Entity, EventEmitter, Priority, Subscription, Task};
use notebook::{IndexSnapshot, IndexState, Note, notes_in, walk_org_files};
use org_model::Document;
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Default number of `.org` files read and parsed per background batch.
pub const INDEX_BATCH_SIZE: usize = 32;

/// Events emitted by [`NotebookIndex`] whenever a new snapshot is published.
#[derive(Clone, Debug)]
pub enum IndexEvent {
    Updated(Arc<IndexSnapshot>),
}

/// Owns the notebook index state and drives off-thread batched scanning.
pub struct NotebookIndex {
    io: IoPool,
    batch_size: usize,
    gate: Option<Arc<WriterGate>>,
    root: PathBuf,
    state: IndexState,
    snapshot: Arc<IndexSnapshot>,
    /// Paths updated directly from live docs during a scan so stale disk batches do not overwrite them.
    live_overrides: HashSet<PathBuf>,
    scan_task: Option<Task<()>>,
    pending_refresh: BTreeSet<PathBuf>,
    refresh_task: Option<Task<()>>,
    watch_sub: Option<Subscription>,
}

impl EventEmitter<IndexEvent> for NotebookIndex {}

impl NotebookIndex {
    pub fn new(root: PathBuf, io: IoPool) -> Self {
        let state = IndexState::new(root.clone());
        let snapshot = state.snapshot();
        Self {
            io,
            batch_size: INDEX_BATCH_SIZE,
            gate: None,
            root,
            state,
            snapshot,
            live_overrides: HashSet::new(),
            scan_task: None,
            pending_refresh: BTreeSet::new(),
            refresh_task: None,
            watch_sub: None,
        }
    }

    pub fn with_batch_size(mut self, size: usize) -> Self {
        self.batch_size = size.max(1);
        self
    }

    pub fn with_gate(mut self, gate: Arc<WriterGate>) -> Self {
        self.gate = Some(gate);
        self
    }

    /// Current immutable snapshot; O(1) `Arc` clone with zero disk I/O on lookup.
    pub fn snapshot(&self) -> Arc<IndexSnapshot> {
        Arc::clone(&self.snapshot)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Update one file's indexed entries from an already-parsed document; returns `true` if titles or IDs changed.
    pub fn update_from_doc(
        &mut self,
        path: &CanonicalPath,
        doc: &Document,
        cx: &mut Context<Self>,
    ) -> bool {
        let entries = notes_in(doc, path.as_path());
        if self.scan_task.is_some() {
            self.live_overrides.insert(path.as_path().to_path_buf());
        }
        if !self
            .state
            .upsert_file(path.as_path().to_path_buf(), entries)
        {
            return false;
        }
        self.publish(cx);
        true
    }

    /// Remove a deleted file from the index; returns `true` if it was present.
    pub fn remove_file(&mut self, path: &Path, cx: &mut Context<Self>) -> bool {
        if !self.state.remove_file(path) {
            return false;
        }
        self.publish(cx);
        true
    }

    /// Walk and parse the notebook in background batches: file I/O on `IoPool`, parsing at `Priority::Low`.
    pub fn start_scan(&mut self, cx: &mut Context<Self>) {
        let root = self.root.clone();
        let io = self.io;
        let batch_size = self.batch_size;
        let gate = self.gate.clone();
        self.live_overrides.clear();
        self.scan_task = Some(cx.spawn(async move |this, cx| {
            let (_guard, cancel) = CancelGuard::new();
            let bg = cx.background_executor().clone();
            let walk_cancel = cancel.clone();
            let files = io
                .run(&bg, move || {
                    walk_org_files(&root, || walk_cancel.is_cancelled())
                })
                .await;
            for chunk in files.chunks(batch_size) {
                if cancel.is_cancelled() {
                    return;
                }
                if let Some(gate) = &gate {
                    gate.wait().await;
                    if cancel.is_cancelled() {
                        return;
                    }
                }
                let batch = chunk.to_vec();
                let parsed = read_and_parse_batch(batch, io, &bg, cancel.clone()).await;
                if cancel.is_cancelled() {
                    return;
                }
                let ok = this.update(cx, |idx, cx| idx.apply_scan_batch(parsed, cx));
                if ok.is_err() {
                    return;
                }
            }
            if !cancel.is_cancelled() {
                let _ = this.update(cx, |idx, cx| idx.finish_scan(cx));
            }
        }));
    }

    fn apply_scan_batch(&mut self, parsed: Vec<(PathBuf, Vec<Note>)>, cx: &mut Context<Self>) {
        let filtered: Vec<_> = parsed
            .into_iter()
            .filter(|(p, _)| !self.live_overrides.contains(p))
            .collect();
        if self.state.upsert_batch(filtered) {
            self.publish(cx);
        }
    }

    fn finish_scan(&mut self, cx: &mut Context<Self>) {
        self.scan_task = None;
        self.live_overrides.clear();
        if self.state.set_ready(true) {
            self.publish(cx);
        }
    }

    /// Subscribe this index once to `watcher` so disk changes update the index regardless of window count.
    pub fn attach_watcher(&mut self, watcher: &Entity<FolderWatcher>, cx: &mut Context<Self>) {
        self.watch_sub = Some(cx.subscribe(
            watcher,
            |idx, _, event: &WatchEvent, cx| match event {
                WatchEvent::Rescan => idx.start_scan(cx),
                WatchEvent::Changed(paths) => idx.apply_disk_changes(paths.clone(), cx),
            },
        ));
    }

    /// Re-read and re-parse changed `.org` files from disk, removing any that were deleted.
    pub fn apply_disk_changes(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.pending_refresh.extend(paths);
        if self.refresh_task.is_none() {
            self.launch_refresh(cx);
        }
    }

    fn launch_refresh(&mut self, cx: &mut Context<Self>) {
        if self.pending_refresh.is_empty() {
            self.refresh_task = None;
            return;
        }
        let batch: Vec<PathBuf> = std::mem::take(&mut self.pending_refresh)
            .into_iter()
            .collect();
        let io = self.io;
        self.refresh_task = Some(cx.spawn(async move |this, cx| {
            let (_guard, cancel) = CancelGuard::new();
            let bg = cx.background_executor().clone();
            let (parsed, removed) = read_refresh_batch(batch, io, &bg, cancel.clone()).await;
            if cancel.is_cancelled() {
                return;
            }
            let _ = this.update(cx, |idx, cx| {
                let mut changed = idx.state.upsert_batch(parsed);
                for path in removed {
                    changed |= idx.state.remove_file(&path);
                }
                if changed {
                    idx.publish(cx);
                }
                idx.launch_refresh(cx);
            });
        }));
    }

    fn publish(&mut self, cx: &mut Context<Self>) {
        let snap = self.state.snapshot();
        self.snapshot = Arc::clone(&snap);
        cx.emit(IndexEvent::Updated(snap));
    }
}

/// Read one batch of files on `IoPool`, then parse them on GPUI's background pool at `Priority::Low`.
async fn read_and_parse_batch(
    paths: Vec<PathBuf>,
    io: IoPool,
    bg: &gpui::BackgroundExecutor,
    cancel: CancelFlag,
) -> Vec<(PathBuf, Vec<Note>)> {
    let read_cancel = cancel.clone();
    let raw = io
        .run(bg, move || {
            let mut out = Vec::with_capacity(paths.len());
            for path in paths {
                if read_cancel.is_cancelled() {
                    break;
                }
                if let Ok(src) = std::fs::read_to_string(&path) {
                    out.push((path, src));
                }
            }
            out
        })
        .await;
    if cancel.is_cancelled() {
        return Vec::new();
    }
    bg.spawn_with_priority(Priority::Low, async move {
        let mut parsed = Vec::with_capacity(raw.len());
        for (path, src) in raw {
            if cancel.is_cancelled() {
                break;
            }
            let entries = notes_in(&org_syntax::parse(&src), &path);
            parsed.push((path, entries));
        }
        parsed
    })
    .await
}

/// Read changed paths from disk on `IoPool`, separating deleted files from files to parse at `Priority::Low`.
async fn read_refresh_batch(
    paths: Vec<PathBuf>,
    io: IoPool,
    bg: &gpui::BackgroundExecutor,
    cancel: CancelFlag,
) -> (Vec<(PathBuf, Vec<Note>)>, Vec<PathBuf>) {
    let read_cancel = cancel.clone();
    let (raw, removed) = io
        .run(bg, move || {
            let mut raw = Vec::new();
            let mut removed = Vec::new();
            for path in paths {
                if read_cancel.is_cancelled() {
                    break;
                }
                match std::fs::read_to_string(&path) {
                    Ok(src) => raw.push((path, src)),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => removed.push(path),
                    Err(_) => {}
                }
            }
            (raw, removed)
        })
        .await;
    if cancel.is_cancelled() {
        return (Vec::new(), Vec::new());
    }
    let parsed = bg
        .spawn_with_priority(Priority::Low, async move {
            let mut out = Vec::with_capacity(raw.len());
            for (path, src) in raw {
                if cancel.is_cancelled() {
                    break;
                }
                let entries = notes_in(&org_syntax::parse(&src), &path);
                out.push((path, entries));
            }
            out
        })
        .await;
    (parsed, removed)
}
