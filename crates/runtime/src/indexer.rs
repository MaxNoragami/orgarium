//! Background notebook indexer publishing immutable `Arc<Index>` snapshots.
use crate::cancel::{CancelFlag, CancelGuard};
use crate::io::{IoPool, WriterGate};
use crate::path::CanonicalPath;
use crate::watcher::{FolderWatcher, WatchEvent};
use gpui::{Context, Entity, EventEmitter, Priority, Subscription, Task};
use notebook::{Index, IndexState, Note, notes_in, walk_org_files};
use org_model::Document;
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Default number of `.org` files read and parsed per background batch.
pub const INDEX_BATCH_SIZE: usize = 32;

/// Emitted by [`NotebookIndex`] whenever a new snapshot is published.
#[derive(Clone, Debug)]
pub enum IndexEvent {
    Updated(Arc<Index>),
}

/// Owns the notebook index state and drives off-thread batched scanning and watcher refreshes.
pub struct NotebookIndex {
    io: IoPool,
    batch_size: usize,
    gate: Option<Arc<WriterGate>>,
    root: PathBuf,
    state: IndexState,
    snapshot: Arc<Index>,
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

    pub fn snapshot(&self) -> Arc<Index> {
        Arc::clone(&self.snapshot)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Update one file from its saved source text; returns `true` only if titles or IDs changed.
    pub fn update_from_text(
        &mut self,
        path: &CanonicalPath,
        text: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        let doc = org_syntax::parse(text);
        self.update_from_doc(path, &doc, cx)
    }

    /// Update one file from an already-parsed document; returns `true` only if titles or IDs changed.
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

    /// Subscribe this index once to `watcher` so disk changes update the index regardless of window count.
    pub fn attach_watcher(&mut self, watcher: &Entity<FolderWatcher>, cx: &mut Context<Self>) {
        self.watch_sub = Some(
            cx.subscribe(watcher, |idx, _, ev: &WatchEvent, cx| match ev {
                WatchEvent::Rescan => idx.start_scan(cx),
                WatchEvent::Changed(paths) => idx.apply_disk_changes(paths.clone(), cx),
            }),
        );
    }

    /// Walk and parse the notebook in background batches: file I/O on `IoPool`, parsing at `Priority::Low`.
    pub fn start_scan(&mut self, cx: &mut Context<Self>) {
        let (root, io, batch_size, gate) = (
            self.root.clone(),
            self.io,
            self.batch_size,
            self.gate.clone(),
        );
        self.live_overrides.clear();
        self.scan_task = Some(cx.spawn(async move |this, cx| {
            let (_guard, cancel) = CancelGuard::new();
            let bg = cx.background_executor().clone();
            let wc = cancel.clone();
            let files = io
                .run(&bg, move || walk_org_files(&root, || wc.is_cancelled()))
                .await;
            let mut seen: HashSet<PathBuf> = files.iter().cloned().collect();
            for chunk in files.chunks(batch_size) {
                if cancel.is_cancelled() {
                    return;
                }
                if let Some(g) = &gate {
                    g.wait().await;
                    if cancel.is_cancelled() {
                        return;
                    }
                }
                let (parsed, removed) =
                    read_and_parse(chunk.to_vec(), io, &bg, cancel.clone()).await;
                for gone in &removed {
                    seen.remove(gone);
                }
                if cancel.is_cancelled() {
                    return;
                }
                let ok = this.update(cx, |idx, cx| {
                    let keep = parsed
                        .into_iter()
                        .filter(|(p, _)| !idx.live_overrides.contains(p))
                        .collect();
                    let mut changed = idx.state.upsert_batch(keep);
                    for gone in &removed {
                        if !idx.live_overrides.contains(gone) {
                            changed |= idx.state.remove_file(gone);
                        }
                    }
                    if changed {
                        idx.publish(cx);
                    }
                });
                if ok.is_err() {
                    return;
                }
            }
            if !cancel.is_cancelled() {
                let _ = this.update(cx, |idx, cx| {
                    idx.scan_task = None;
                    let overrides = std::mem::take(&mut idx.live_overrides);
                    let mut changed = idx
                        .state
                        .retain_paths(|p| seen.contains(p) || overrides.contains(p));
                    changed |= idx.state.set_ready(true);
                    if changed {
                        idx.publish(cx);
                    }
                });
            }
        }));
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
            let (parsed, removed) = read_and_parse(batch, io, &bg, cancel.clone()).await;
            if cancel.is_cancelled() {
                return;
            }
            let _ = this.update(cx, |idx, cx| {
                if idx.scan_task.is_some() {
                    for (path, _) in &parsed {
                        idx.live_overrides.insert(path.clone());
                    }
                    for path in &removed {
                        idx.live_overrides.insert(path.clone());
                    }
                }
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

/// Read `paths` on `IoPool`, separating missing files from files parsed at `Priority::Low`.
async fn read_and_parse(
    paths: Vec<PathBuf>,
    io: IoPool,
    bg: &gpui::BackgroundExecutor,
    cancel: CancelFlag,
) -> (Vec<(PathBuf, Vec<Note>)>, Vec<PathBuf>) {
    let rc = cancel.clone();
    let (raw, removed) = io
        .run(bg, move || {
            let (mut raw, mut removed) = (Vec::new(), Vec::new());
            for path in paths {
                if rc.is_cancelled() {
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
                out.push((path.clone(), notes_in(&org_syntax::parse(&src), &path)));
            }
            out
        })
        .await;
    (parsed, removed)
}
