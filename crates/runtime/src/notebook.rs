//! Unified notebook entity owning the watcher, generation-ordered index, and store event routing.
use crate::io::unblock;
use crate::path::CanonicalPath;
use crate::store::DocumentStore;
use crate::watch::{WatchEvent, WatchSource, debounce_loop, start_os_watcher};
use gpui::{App, AppContext, Context, Entity, EventEmitter, Priority, Task};
use notebook::{Filter, Index, Note, Scope, notes_in};
use notify::RecommendedWatcher;
use org_model::Document;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Default number of `.org` files read and parsed per background batch.
const INDEX_BATCH_SIZE: usize = 32;
struct CancelOnDrop(Arc<AtomicBool>);
impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

/// Pure, generation-ordered index state producing immutable `Arc<Index>` snapshots.
#[derive(Clone, Debug)]
pub struct LiveIndex {
    root: PathBuf,
    files: BTreeMap<PathBuf, (u64, Option<Vec<Note>>)>,
    folders: Vec<PathBuf>,
    gen_seq: u64,
    scan_floor: u64,
    ready: bool,
}

impl LiveIndex {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            files: BTreeMap::new(),
            folders: Vec::new(),
            gen_seq: 0,
            scan_floor: 0,
            ready: false,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn next_gen(&mut self) -> u64 {
        self.gen_seq += 1;
        self.gen_seq
    }

    /// Record a live edit for `path` at a fresh generation; returns `true` only if entries changed.
    pub fn upsert(&mut self, path: PathBuf, entries: Vec<Note>) -> bool {
        let g = self.next_gen();
        self.apply_changes(g, vec![(path, entries)], Vec::new())
    }

    /// Remove `path` at a fresh generation; returns `true` if it held indexed entries.
    pub fn remove(&mut self, path: PathBuf) -> bool {
        let g = self.next_gen();
        self.apply_changes(g, Vec::new(), vec![path])
    }

    /// Apply parsed files and removals from `op_gen`, ignoring any path with a newer generation.
    pub fn apply_changes(
        &mut self,
        op_gen: u64,
        parsed: Vec<(PathBuf, Vec<Note>)>,
        removed: Vec<PathBuf>,
    ) -> bool {
        let mut changed = false;
        let updates = parsed
            .into_iter()
            .map(|(p, v)| (p, Some(v)))
            .chain(removed.into_iter().map(|p| (p, None)));
        for (path, next) in updates {
            let floor = self
                .files
                .get(&path)
                .map_or(self.scan_floor, |(g, _)| (*g).max(self.scan_floor));
            if floor > op_gen {
                continue;
            }
            changed |= self.files.get(&path).and_then(|(_, v)| v.as_ref()) != next.as_ref();
            self.files.insert(path, (op_gen, next));
        }
        changed
    }

    /// Takes the folders a scan found; returns `true` if they changed.
    pub fn set_folders(&mut self, folders: Vec<PathBuf>) -> bool {
        let changed = self.folders != folders;
        self.folders = folders;
        changed
    }

    /// Prune entries absent from `seen` at or before `scan_gen` and mark the index ready.
    pub fn finish_scan(&mut self, scan_gen: u64, seen: &HashSet<PathBuf>) -> bool {
        let mut changed = false;
        self.scan_floor = self.scan_floor.max(scan_gen);
        self.files.retain(|p, (g, v)| {
            if *g > scan_gen {
                return true;
            }
            if !seen.contains(p) {
                changed |= v.is_some();
                return false;
            }
            v.is_some()
        });
        if !self.ready {
            self.ready = true;
            changed = true;
        }
        changed
    }

    pub fn snapshot(&self) -> Arc<Index> {
        let notes = self
            .files
            .values()
            .filter_map(|(_, v)| v.as_ref())
            .flatten()
            .cloned()
            .collect();
        let index = Index::from_notes(self.root.clone(), notes, self.ready);
        Arc::new(index.with_folders(self.folders.clone()))
    }
}

/// Owns one notebook's watcher, generation-ordered index, and scan/refresh tasks, emitting `Arc<Index>` snapshots.
pub struct Notebook {
    scope: Scope,
    /// Which changes count: by the scope alone until the first scan reads the ignore files.
    filter: Arc<Filter>,
    index: LiveIndex,
    snapshot: Arc<Index>,
    store: Entity<DocumentStore>,
    batch_size: usize,
    _watcher: Option<RecommendedWatcher>,
    _watch_task: Task<()>,
    scan_task: Option<Task<()>>,
    pending_refresh: BTreeSet<PathBuf>,
    refresh_task: Option<Task<()>>,
}

impl EventEmitter<Arc<Index>> for Notebook {}

impl Notebook {
    /// Open the notebook `scope` covers, activating `source` before the initial scan and routing events to `store`.
    pub fn open(
        scope: Scope,
        store: Entity<DocumentStore>,
        source: WatchSource,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| {
            let index = LiveIndex::new(scope.root().to_path_buf());
            let snapshot = index.snapshot();
            let watched = scope.clone();
            let _watch_task = cx.spawn(async move |this, cx| {
                let rx = match source {
                    WatchSource::Channel(rx) => Some(rx),
                    WatchSource::Os => {
                        let bg = cx.background_executor().clone();
                        match unblock(&bg, move || start_os_watcher(&watched)).await {
                            Ok((w, rx)) => {
                                if this
                                    .update(cx, |nb: &mut Self, _| nb._watcher = Some(w))
                                    .is_err()
                                {
                                    return;
                                }
                                Some(rx)
                            }
                            Err(_) => None,
                        }
                    }
                };
                if this.update(cx, |nb, cx| nb.start_scan(cx)).is_err() {
                    return;
                }
                if let Some(rx) = rx {
                    debounce_loop(this, cx, rx).await;
                }
            });
            Self {
                filter: Arc::new(scope.filter()),
                scope,
                index,
                snapshot,
                store,
                batch_size: INDEX_BATCH_SIZE,
                _watcher: None,
                _watch_task,
                scan_task: None,
                pending_refresh: BTreeSet::new(),
                refresh_task: None,
            }
        })
    }

    pub fn set_batch_size(&mut self, size: usize) {
        self.batch_size = size.max(1);
    }

    pub fn snapshot(&self) -> Arc<Index> {
        Arc::clone(&self.snapshot)
    }

    pub fn root(&self) -> &Path {
        self.index.root()
    }

    pub fn scope(&self) -> &Scope {
        &self.scope
    }

    pub(crate) fn filter(&self) -> Arc<Filter> {
        Arc::clone(&self.filter)
    }

    pub fn update_from_doc(
        &mut self,
        path: &CanonicalPath,
        doc: &Document,
        cx: &mut Context<Self>,
    ) -> bool {
        let changed = self
            .index
            .upsert(path.as_path().to_path_buf(), notes_in(doc, path.as_path()));
        if changed {
            self.publish(cx);
        }
        changed
    }

    pub fn update_from_text(
        &mut self,
        path: &CanonicalPath,
        text: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        self.update_from_doc(path, &org_syntax::parse(text), cx)
    }

    /// Route one coalesced watcher event to both the index and the document store.
    pub fn dispatch_watch_event(&mut self, event: &WatchEvent, cx: &mut Context<Self>) {
        match event {
            WatchEvent::Rescan => self.start_scan(cx),
            WatchEvent::Changed(paths) => {
                self.pending_refresh.extend(paths.iter().cloned());
                if self.refresh_task.is_none() {
                    self.launch_refresh(cx);
                }
            }
        }
        self.store
            .update(cx, |s, cx| s.notify_watch_event(event, cx));
    }

    fn start_scan(&mut self, cx: &mut Context<Self>) {
        let (scope, batch_size, scan_gen) =
            (self.scope.clone(), self.batch_size, self.index.next_gen());
        self.scan_task = Some(cx.spawn(async move |this, cx| {
            let cancel = Arc::new(AtomicBool::new(false));
            let (_guard, bg, wc) = (
                CancelOnDrop(Arc::clone(&cancel)),
                cx.background_executor().clone(),
                Arc::clone(&cancel),
            );
            let scan = unblock(&bg, move || scope.scan(|| wc.load(Ordering::Acquire))).await;
            let (files, folders, filter) = (scan.notes, scan.folders, scan.filter);
            if cancel.load(Ordering::Acquire)
                || this
                    .update(cx, |nb, cx| {
                        nb.filter = Arc::new(filter);
                        if nb.index.set_folders(folders) {
                            nb.publish(cx);
                        }
                    })
                    .is_err()
            {
                return;
            }
            let mut seen: HashSet<PathBuf> = files.iter().cloned().collect();
            for chunk in files.chunks(batch_size) {
                if cancel.load(Ordering::Acquire) {
                    return;
                }
                let (parsed, removed) = read_and_parse(chunk.to_vec(), &bg, &cancel).await;
                removed.iter().for_each(|g| {
                    seen.remove(g);
                });
                if cancel.load(Ordering::Acquire)
                    || this
                        .update(cx, |nb, cx| {
                            if nb.index.apply_changes(scan_gen, parsed, removed) {
                                nb.publish(cx);
                            }
                        })
                        .is_err()
                {
                    return;
                }
            }
            if !cancel.load(Ordering::Acquire) {
                let _ = this.update(cx, |nb, cx| {
                    nb.scan_task = None;
                    if nb.index.finish_scan(scan_gen, &seen) {
                        nb.publish(cx);
                    }
                });
            }
        }));
    }

    fn launch_refresh(&mut self, cx: &mut Context<Self>) {
        if self.pending_refresh.is_empty() {
            self.refresh_task = None;
            return;
        }
        let batch: Vec<_> = std::mem::take(&mut self.pending_refresh)
            .into_iter()
            .collect();
        let refresh_gen = self.index.next_gen();
        self.refresh_task = Some(cx.spawn(async move |this, cx| {
            let cancel = Arc::new(AtomicBool::new(false));
            let _guard = CancelOnDrop(Arc::clone(&cancel));
            let (parsed, removed) =
                read_and_parse(batch, &cx.background_executor().clone(), &cancel).await;
            if !cancel.load(Ordering::Acquire) {
                let _ = this.update(cx, |nb, cx| {
                    if nb.index.apply_changes(refresh_gen, parsed, removed) {
                        nb.publish(cx);
                    }
                    nb.launch_refresh(cx);
                });
            }
        }));
    }

    /// Drop `path` from the index, as for a note shown but never written.
    pub fn forget(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.index.remove(path.to_path_buf()) {
            self.publish(cx);
        }
    }

    fn publish(&mut self, cx: &mut Context<Self>) {
        let snap = self.index.snapshot();
        self.snapshot = Arc::clone(&snap);
        cx.emit(snap);
    }
}

async fn read_and_parse(
    paths: Vec<PathBuf>,
    bg: &gpui::BackgroundExecutor,
    cancel: &Arc<AtomicBool>,
) -> (Vec<(PathBuf, Vec<Note>)>, Vec<PathBuf>) {
    let rc = Arc::clone(cancel);
    let (raw, removed) = unblock(bg, move || {
        let (mut raw, mut removed) = (Vec::new(), Vec::new());
        for path in paths {
            if rc.load(Ordering::Acquire) {
                break;
            }
            match std::fs::read(&path) {
                Ok(bytes) => match String::from_utf8(bytes) {
                    Ok(src) => raw.push((path, src)),
                    Err(_) => removed.push(path),
                },
                Err(e) if matches!(e.kind(), ErrorKind::Interrupted | ErrorKind::WouldBlock) => {}
                Err(_) => removed.push(path),
            }
        }
        (raw, removed)
    })
    .await;
    if cancel.load(Ordering::Acquire) {
        return (Vec::new(), Vec::new());
    }
    let pc = Arc::clone(cancel);
    let parsed = bg
        .spawn_with_priority(Priority::Low, async move {
            raw.into_iter()
                .take_while(|_| !pc.load(Ordering::Acquire))
                .map(|(p, src)| (p.clone(), notes_in(&org_syntax::parse(&src), &p)))
                .collect()
        })
        .await;
    (parsed, removed)
}
