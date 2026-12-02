//! Unified notebook entity owning the folder watcher, generation-ordered index, and store event routing.
use crate::io::unblock;
use crate::path::CanonicalPath;
use crate::store::DocumentStore;
use gpui::{App, AppContext, AsyncApp, Context, Entity, EventEmitter, Priority, Task, WeakEntity};
use notebook::{Index, Note, notes_in, walk_org_files};
use notify::event::{CreateKind, ModifyKind, RemoveKind};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use org_model::Document;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Default number of `.org` files read and parsed per background batch.
pub const INDEX_BATCH_SIZE: usize = 32;
/// Coalescing window for bursts of filesystem events (such as `git checkout`).
pub const WATCH_DEBOUNCE: Duration = Duration::from_millis(100);

/// Coalesced filesystem notification for a watched notebook root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WatchEvent {
    Changed(Vec<PathBuf>),
    Rescan,
}

/// Source of raw filesystem events for [`Notebook::open`].
pub enum WatchSource {
    Os,
    Channel(async_channel::Receiver<notify::Result<Event>>),
}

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
    gen_seq: u64,
    ready: bool,
    revision: u64,
}

impl LiveIndex {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            files: BTreeMap::new(),
            gen_seq: 0,
            ready: false,
            revision: 0,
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
            if self.files.get(&path).is_some_and(|(g, _)| *g > op_gen) {
                continue;
            }
            changed |= self.files.get(&path).and_then(|(_, v)| v.as_ref()) != next.as_ref();
            self.files.insert(path, (op_gen, next));
        }
        if changed {
            self.revision += 1;
        }
        changed
    }

    /// Prune entries absent from `seen` at or before `scan_gen` and mark the index ready.
    pub fn finish_scan(&mut self, scan_gen: u64, seen: &HashSet<PathBuf>) -> bool {
        let mut changed = false;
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
        if changed {
            self.revision += 1;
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
        Arc::new(Index::from_notes(
            self.root.clone(),
            notes,
            self.ready,
            self.revision,
        ))
    }
}

/// Owns one notebook's watcher, generation-ordered index, and scan/refresh tasks, emitting `Arc<Index>` snapshots.
pub struct Notebook {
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
    /// Open `root`, activating `source` before the initial scan and routing events to index and `store`.
    pub fn open(
        root: PathBuf,
        store: Entity<DocumentStore>,
        source: WatchSource,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| {
            let index = LiveIndex::new(root.clone());
            let snapshot = index.snapshot();
            let _watch_task = cx.spawn(async move |this, cx| {
                let rx = match source {
                    WatchSource::Channel(rx) => Some(rx),
                    WatchSource::Os => {
                        let (bg, r) = (cx.background_executor().clone(), root.clone());
                        match unblock(&bg, move || start_os_watcher(&r)).await {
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
                    debounce_loop(this, cx, root, rx).await;
                }
            });
            Self {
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
        let (root, batch_size, scan_gen) = (
            self.index.root().to_path_buf(),
            self.batch_size,
            self.index.next_gen(),
        );
        self.scan_task = Some(cx.spawn(async move |this, cx| {
            let cancel = Arc::new(AtomicBool::new(false));
            let (_guard, bg, wc) = (
                CancelOnDrop(Arc::clone(&cancel)),
                cx.background_executor().clone(),
                Arc::clone(&cancel),
            );
            let files = unblock(&bg, move || {
                walk_org_files(&root, || wc.load(Ordering::Acquire))
            })
            .await;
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

    fn publish(&mut self, cx: &mut Context<Self>) {
        let snap = self.index.snapshot();
        self.snapshot = Arc::clone(&snap);
        cx.emit(snap);
    }
}

/// Start the OS recursive watcher for `root`, returning the watcher handle and raw notify channel.
pub fn start_os_watcher(
    root: &Path,
) -> notify::Result<(
    RecommendedWatcher,
    async_channel::Receiver<notify::Result<Event>>,
)> {
    let (tx, rx) = async_channel::unbounded();
    let mut watcher = notify::recommended_watcher(move |res| {
        let _ = tx.try_send(res);
    })?;
    watcher.watch(root, RecursiveMode::Recursive)?;
    Ok((watcher, rx))
}

async fn debounce_loop(
    this: WeakEntity<Notebook>,
    cx: &mut AsyncApp,
    root: PathBuf,
    rx: async_channel::Receiver<notify::Result<Event>>,
) {
    let (mut paths, mut rescan) = (BTreeSet::new(), false);
    while let Ok(first) = rx.recv().await {
        collect(first, &root, &mut paths, &mut rescan);
        cx.background_executor().timer(WATCH_DEBOUNCE).await;
        while let Ok(more) = rx.try_recv() {
            collect(more, &root, &mut paths, &mut rescan);
        }
        let event = if rescan {
            (paths.clear(), rescan = false);
            Some(WatchEvent::Rescan)
        } else {
            (!paths.is_empty())
                .then(|| WatchEvent::Changed(std::mem::take(&mut paths).into_iter().collect()))
        };
        if let Some(ev) = event
            && this
                .update(cx, |nb, cx| nb.dispatch_watch_event(&ev, cx))
                .is_err()
        {
            return;
        }
    }
}

fn collect(
    msg: notify::Result<Event>,
    root: &Path,
    paths: &mut BTreeSet<PathBuf>,
    rescan: &mut bool,
) {
    let Ok(ev) = msg else {
        *rescan = true;
        return;
    };
    if ev.need_rescan() {
        *rescan = true;
        return;
    }
    if matches!(ev.kind, EventKind::Access(_)) {
        return;
    }
    let dir_kind = matches!(
        ev.kind,
        EventKind::Create(CreateKind::Folder) | EventKind::Remove(RemoveKind::Folder)
    );
    let maybe_dir_gone = matches!(
        ev.kind,
        EventKind::Modify(ModifyKind::Name(_)) | EventKind::Remove(RemoveKind::Any)
    );
    for path in ev.paths {
        let rel = path.strip_prefix(root).unwrap_or(&path);
        if rel
            .components()
            .any(|c| matches!(c, Component::Normal(n) if n.to_string_lossy().starts_with('.')))
        {
            continue;
        }
        if dir_kind || path.is_dir() || (maybe_dir_gone && path.extension().is_none()) {
            *rescan = true;
            return;
        }
        if path.extension().is_some_and(|e| e == "org") {
            paths.insert(path);
        }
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
