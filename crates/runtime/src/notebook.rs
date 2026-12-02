//! Unified notebook unit owning a folder watcher and index and routing disk events to the store.
use crate::indexer::{IndexEvent, NotebookIndex};
use crate::path::CanonicalPath;
use crate::store::DocumentStore;
use crate::watcher::{FolderWatcher, RawWatchEvent, WatchEvent};
use gpui::{App, AppContext, Context, Entity, EventEmitter, Subscription};
use notebook::Index;
use org_model::Document;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Owns one notebook's [`FolderWatcher`] and [`NotebookIndex`] and feeds watch events into [`DocumentStore`].
pub struct Notebook {
    index: Entity<NotebookIndex>,
    store: Entity<DocumentStore>,
    _watcher: Option<Entity<FolderWatcher>>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<IndexEvent> for Notebook {}

impl Notebook {
    /// Open `root`, starting the OS watcher before the initial scan and routing events to index and `store`.
    pub fn open(root: PathBuf, store: Entity<DocumentStore>, cx: &mut App) -> Entity<Self> {
        let index = cx.new(|_| NotebookIndex::new(root.clone()));
        #[cfg(not(any(test, feature = "test-support")))]
        let watcher = {
            let scan_idx = index.downgrade();
            Some(FolderWatcher::spawn_then(
                root,
                move |cx| {
                    let _ = scan_idx.update(cx, |idx, cx| idx.start_scan(cx));
                },
                cx,
            ))
        };
        #[cfg(any(test, feature = "test-support"))]
        let watcher = {
            index.update(cx, |idx, cx| idx.start_scan(cx));
            None
        };
        Self::build(index, store, watcher, cx)
    }

    /// Open `root` driven by a deterministic raw watch channel, starting the watcher before the initial scan.
    pub fn from_watch_channel(
        root: PathBuf,
        store: Entity<DocumentStore>,
        rx: async_channel::Receiver<RawWatchEvent>,
        cx: &mut App,
    ) -> Entity<Self> {
        let index = cx.new(|_| NotebookIndex::new(root.clone()));
        let watcher = FolderWatcher::from_channel(root, None, rx, cx);
        let notebook = Self::build(index.clone(), store, Some(watcher), cx);
        index.update(cx, |idx, cx| idx.start_scan(cx));
        notebook
    }

    fn build(
        index: Entity<NotebookIndex>,
        store: Entity<DocumentStore>,
        watcher: Option<Entity<FolderWatcher>>,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| {
            let mut subs =
                vec![cx.subscribe(&index, |_, _, ev: &IndexEvent, cx| cx.emit(ev.clone()))];
            if let Some(w) = &watcher {
                subs.push(cx.subscribe(w, |nb: &mut Self, _, ev: &WatchEvent, cx| {
                    nb.dispatch_watch_event(ev, cx)
                }));
            }
            Self {
                index,
                store,
                _watcher: watcher,
                _subs: subs,
            }
        })
    }

    pub fn snapshot(&self, cx: &App) -> Arc<Index> {
        self.index.read(cx).snapshot()
    }

    pub fn root<'a>(&self, cx: &'a App) -> &'a Path {
        self.index.read(cx).root()
    }

    pub fn update_from_doc(
        &mut self,
        path: &CanonicalPath,
        doc: &Document,
        cx: &mut Context<Self>,
    ) -> bool {
        self.index
            .update(cx, |idx, cx| idx.update_from_doc(path, doc, cx))
    }

    pub fn update_from_text(
        &mut self,
        path: &CanonicalPath,
        text: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        self.index
            .update(cx, |idx, cx| idx.update_from_text(path, text, cx))
    }

    /// Route one coalesced watcher event to both the index and the document store.
    pub fn dispatch_watch_event(&mut self, event: &WatchEvent, cx: &mut Context<Self>) {
        match event {
            WatchEvent::Rescan => self.index.update(cx, |idx, cx| idx.start_scan(cx)),
            WatchEvent::Changed(paths) => self
                .index
                .update(cx, |idx, cx| idx.apply_disk_changes(paths.clone(), cx)),
        }
        self.store
            .update(cx, |s, cx| s.notify_watch_event(event, cx));
    }
}
