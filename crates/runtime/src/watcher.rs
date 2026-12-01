//! Debounced folder watcher feeding open notes and the notebook index.
use crate::io::IoPool;
use gpui::{App, AppContext, AsyncApp, Entity, EventEmitter, Task, WeakEntity};
use notify::event::{CreateKind, ModifyKind, RemoveKind};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

/// Coalescing window for bursts of filesystem events (such as `git checkout`).
pub const WATCH_DEBOUNCE: Duration = Duration::from_millis(100);

/// Coalesced filesystem notification for a watched notebook root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WatchEvent {
    /// One or more `.org` files were created, modified, renamed, or deleted.
    Changed(Vec<PathBuf>),
    /// The OS event queue overflowed or a directory subtree changed; callers should rescan.
    Rescan,
}

/// Low-level notification delivered from the OS watcher (or a deterministic test channel).
#[derive(Debug)]
pub enum RawWatchEvent {
    Event(Event),
    Error,
}

/// Watches a notebook folder on one dedicated `notify` thread and emits debounced [`WatchEvent`]s.
pub struct FolderWatcher {
    _watcher: Option<RecommendedWatcher>,
    _task: Task<()>,
}

impl EventEmitter<WatchEvent> for FolderWatcher {}

/// Start the raw OS watcher for `root`, returning the watcher handle and raw event channel.
pub fn start_raw_watcher(
    root: &Path,
) -> notify::Result<(RecommendedWatcher, async_channel::Receiver<RawWatchEvent>)> {
    let (tx, rx) = async_channel::unbounded::<RawWatchEvent>();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
        let msg = match res {
            Ok(ev) => RawWatchEvent::Event(ev),
            Err(_) => RawWatchEvent::Error,
        };
        let _ = tx.try_send(msg);
    })?;
    watcher.watch(root, RecursiveMode::Recursive)?;
    Ok((watcher, rx))
}

impl FolderWatcher {
    /// Start watching `root` recursively without blocking the UI thread; invokes `on_ready` once watching is active (or failed).
    pub fn spawn_then(
        root: PathBuf,
        io: IoPool,
        on_ready: impl FnOnce(&mut AsyncApp) + 'static,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| {
            let task = cx.spawn(async move |this, cx| {
                let bg = cx.background_executor().clone();
                let watch_root = root.clone();
                let started = io.run(&bg, move || start_raw_watcher(&watch_root)).await;
                let rx = match started {
                    Ok((watcher, rx)) => {
                        if this
                            .update(cx, |w: &mut Self, _| w._watcher = Some(watcher))
                            .is_err()
                        {
                            return;
                        }
                        Some(rx)
                    }
                    Err(_) => None,
                };
                on_ready(cx);
                if let Some(rx) = rx {
                    debounce_loop(this, cx, root, rx).await;
                }
            });
            Self {
                _watcher: None,
                _task: task,
            }
        })
    }

    /// Start watching `root` recursively without blocking the UI thread.
    pub fn spawn(root: PathBuf, io: IoPool, cx: &mut App) -> Entity<Self> {
        Self::spawn_then(root, io, |_| {}, cx)
    }

    /// Drive debouncing and filtering from `rx` (used by deterministic tests).
    pub fn from_channel(
        root: PathBuf,
        watcher: Option<RecommendedWatcher>,
        rx: async_channel::Receiver<RawWatchEvent>,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| {
            let task = cx.spawn(async move |this, cx| {
                debounce_loop(this, cx, root, rx).await;
            });
            Self {
                _watcher: watcher,
                _task: task,
            }
        })
    }
}

async fn debounce_loop(
    this: WeakEntity<FolderWatcher>,
    cx: &mut AsyncApp,
    root: PathBuf,
    rx: async_channel::Receiver<RawWatchEvent>,
) {
    let mut paths = BTreeSet::new();
    let mut rescan = false;
    while let Ok(first) = rx.recv().await {
        collect(first, &root, &mut paths, &mut rescan);
        cx.background_executor().timer(WATCH_DEBOUNCE).await;
        while let Ok(more) = rx.try_recv() {
            collect(more, &root, &mut paths, &mut rescan);
        }
        let event = if rescan {
            paths.clear();
            rescan = false;
            Some(WatchEvent::Rescan)
        } else if !paths.is_empty() {
            let batch = std::mem::take(&mut paths).into_iter().collect();
            Some(WatchEvent::Changed(batch))
        } else {
            None
        };
        if let Some(ev) = event
            && this.update(cx, |_, cx| cx.emit(ev)).is_err()
        {
            return;
        }
    }
}

fn collect(msg: RawWatchEvent, root: &Path, paths: &mut BTreeSet<PathBuf>, rescan: &mut bool) {
    match msg {
        RawWatchEvent::Error => *rescan = true,
        RawWatchEvent::Event(ev) => {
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
                if is_hidden(&path, root) {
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
    }
}

fn is_hidden(path: &Path, root: &Path) -> bool {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.components().any(
        |comp| matches!(comp, Component::Normal(name) if name.to_string_lossy().starts_with('.')),
    )
}

/// True when `path` is a non-hidden `.org` file under `root` (skipping `.git`, temp files, etc.).
pub fn is_relevant_org(path: &Path, root: &Path) -> bool {
    !is_hidden(path, root) && path.extension().is_some_and(|e| e == "org")
}
