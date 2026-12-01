//! Background notebook indexer publishing immutable `Arc<Index>` snapshots with per-path generation ordering.
use crate::cancel::{CancelFlag, CancelGuard};
use crate::io::{IoPool, WriterGate};
use crate::path::CanonicalPath;
use gpui::{Context, EventEmitter, Priority, Task};
use notebook::{Index, IndexState, Note, notes_in, walk_org_files};
use org_model::Document;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Default number of `.org` files read and parsed per background batch.
pub const INDEX_BATCH_SIZE: usize = 32;

/// Emitted whenever a new [`Index`] snapshot is published.
#[derive(Clone, Debug)]
pub enum IndexEvent {
    Updated(Arc<Index>),
}

/// Classification of an index file read distinguishing missing, unindexable, unreadable, and transient errors.
enum ReadKind {
    Ok(String),
    Deleted,
    Unindexable,
    Unreadable,
    Transient,
}

/// Owns the notebook index state and drives off-thread batched scanning and per-path generation-ordered refreshes.
pub struct NotebookIndex {
    io: IoPool,
    batch_size: usize,
    gate: Option<Arc<WriterGate>>,
    root: PathBuf,
    state: IndexState,
    snapshot: Arc<Index>,
    gen_seq: u64,
    path_gen: BTreeMap<PathBuf, u64>,
    scan_task: Option<Task<()>>,
    pending_refresh: BTreeSet<PathBuf>,
    refresh_task: Option<Task<()>>,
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
            gen_seq: 0,
            path_gen: BTreeMap::new(),
            scan_task: None,
            pending_refresh: BTreeSet::new(),
            refresh_task: None,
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
        let g = self.bump_gen();
        let pb = path.as_path().to_path_buf();
        self.path_gen.insert(pb.clone(), g);
        let entries = notes_in(doc, path.as_path());
        if !self.state.upsert_file(pb, entries) {
            return false;
        }
        self.publish(cx);
        true
    }

    /// Walk and parse the notebook in background batches: file I/O on `IoPool`, parsing at `Priority::Low`.
    pub fn start_scan(&mut self, cx: &mut Context<Self>) {
        let (root, io, batch_size, gate) = (
            self.root.clone(),
            self.io,
            self.batch_size,
            self.gate.clone(),
        );
        let scan_gen = self.bump_gen();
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
                    idx.apply_batch(scan_gen, parsed, removed, cx);
                });
                if ok.is_err() {
                    return;
                }
            }
            if !cancel.is_cancelled() {
                let _ = this.update(cx, |idx, cx| {
                    idx.scan_task = None;
                    let path_gen = &idx.path_gen;
                    let mut changed = idx.state.retain_paths(|p| {
                        seen.contains(p) || path_gen.get(p).copied().unwrap_or(0) > scan_gen
                    });
                    changed |= idx.state.set_ready(true);
                    if changed {
                        idx.publish(cx);
                    }
                });
            }
        }));
    }

    /// Re-read and re-parse changed `.org` files from disk, removing deleted or unreadable ones.
    pub fn apply_disk_changes(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.pending_refresh.extend(paths);
        if self.refresh_task.is_none() {
            self.launch_refresh(cx);
        }
    }

    fn bump_gen(&mut self) -> u64 {
        self.gen_seq += 1;
        self.gen_seq
    }

    fn accept(&mut self, path: &Path, op_gen: u64) -> bool {
        if self.path_gen.get(path).copied().unwrap_or(0) > op_gen {
            return false;
        }
        self.path_gen.insert(path.to_path_buf(), op_gen);
        true
    }

    fn apply_batch(
        &mut self,
        op_gen: u64,
        parsed: Vec<(PathBuf, Vec<Note>)>,
        removed: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let keep: Vec<_> = parsed
            .into_iter()
            .filter(|(p, _)| self.accept(p, op_gen))
            .collect();
        let mut changed = self.state.upsert_batch(keep);
        for gone in removed {
            if self.accept(&gone, op_gen) {
                changed |= self.state.remove_file(&gone);
            }
        }
        if changed {
            self.publish(cx);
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
        let refresh_gen = self.bump_gen();
        let io = self.io;
        self.refresh_task = Some(cx.spawn(async move |this, cx| {
            let (_guard, cancel) = CancelGuard::new();
            let bg = cx.background_executor().clone();
            let (parsed, removed) = read_and_parse(batch, io, &bg, cancel.clone()).await;
            if cancel.is_cancelled() {
                return;
            }
            let _ = this.update(cx, |idx, cx| {
                idx.apply_batch(refresh_gen, parsed, removed, cx);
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

fn classify_read(path: &Path) -> ReadKind {
    match std::fs::read(path) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(src) => ReadKind::Ok(src),
            Err(_) => ReadKind::Unindexable,
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => ReadKind::Deleted,
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::Interrupted | std::io::ErrorKind::WouldBlock
            ) =>
        {
            ReadKind::Transient
        }
        Err(_) => ReadKind::Unreadable,
    }
}

/// Read `paths` on `IoPool`, separating removable files from files parsed at `Priority::Low`.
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
                match classify_read(&path) {
                    ReadKind::Ok(src) => raw.push((path, src)),
                    ReadKind::Deleted | ReadKind::Unindexable | ReadKind::Unreadable => {
                        removed.push(path);
                    }
                    ReadKind::Transient => {}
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
