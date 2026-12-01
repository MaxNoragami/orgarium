//! Folder watcher handling, auto-reload (deferred while leased), and conflict resolution.
use super::{Arrival, Shell};
use gpui::{Context, Entity, Window};
use runtime::{ContentHash, FolderWatcher, WatchEvent};

impl Shell {
    pub(super) fn on_watch(
        &mut self,
        _: &Entity<FolderWatcher>,
        event: &WatchEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_watch_event(event, window, cx);
    }

    /// Process a debounced filesystem event for the open note (and index in watcher-less tests).
    pub(super) fn handle_watch_event(
        &mut self,
        event: &WatchEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let drive_index = self._watcher.is_none();
        match event {
            WatchEvent::Rescan => {
                if drive_index {
                    self.index.update(cx, |idx, cx| idx.start_scan(cx));
                }
                self.check_open_note_on_disk(window, cx);
            }
            WatchEvent::Changed(paths) => {
                if drive_index {
                    self.index
                        .update(cx, |idx, cx| idx.apply_disk_changes(paths.clone(), cx));
                }
                let open_touched = paths.iter().any(|p| p == self.path.as_path());
                if open_touched {
                    self.check_open_note_on_disk(window, cx);
                }
            }
        }
    }

    /// Check whether the open note changed externally on disk; ignore self-writes by base hash.
    fn check_open_note_on_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let store = self.store.clone();
        self.pending_reload_task = Some(cx.spawn_in(window, async move |this, cx| {
            let read = store
                .read_with(cx, |s, cx| s.read_existing(path.clone(), cx))
                .await;
            let Ok((disk_text, disk_hash)) = read else {
                return;
            };
            let _ = this.update_in(cx, |s, window, cx| {
                if s.path != path {
                    return;
                }
                if s.store.read(cx).base_hash(&path) == Some(disk_hash) {
                    return;
                }
                if s.store.read(cx).is_clean(&path) {
                    if s.is_blocked(cx) {
                        s.pending_reload = Some((disk_text, disk_hash));
                    } else {
                        s.apply_reload(disk_text, disk_hash, window, cx);
                    }
                } else {
                    s.store
                        .update(cx, |store, cx| store.mark_conflict(&path, cx));
                }
            });
        }));
    }

    /// Apply a disk reload, keeping the caret near its previous line and column.
    pub(super) fn apply_reload(
        &mut self,
        text: String,
        hash: ContentHash,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (old_text, old_caret) = {
            let page = self.page.read(cx);
            (page.text().to_owned(), page.editor.sel.head)
        };
        let caret = remap_caret(&old_text, old_caret, &text);
        let path = self.path.clone();
        self.pending_reload = None;
        self.conflict = false;
        let _ = self.commit_open(path, text, hash, Arrival::Caret(caret), window, cx);
    }

    /// Flush a reload that was deferred while an overlay or lease held a draft.
    pub(super) fn maybe_flush_deferred_reload(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pending_reload.is_none() || self.is_blocked(cx) {
            return;
        }
        let weak = cx.entity().downgrade();
        window.defer(cx, move |window, cx| {
            let _ = weak.update(cx, |s, cx| {
                if s.is_blocked(cx) {
                    return;
                }
                if let Some((text, hash)) = s.pending_reload.take()
                    && s.store.read(cx).is_clean(&s.path)
                {
                    s.apply_reload(text, hash, window, cx);
                }
            });
        });
    }

    /// Conflict action: discard un-flushed local edits and load the disk version.
    pub(super) fn reload_from_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_blocked(cx) {
            return;
        }
        let path = self.path.clone();
        let store = self.store.clone();
        self.pending_reload_task = Some(cx.spawn_in(window, async move |this, cx| {
            let read = store
                .read_with(cx, |s, cx| s.read_existing(path.clone(), cx))
                .await;
            let _ = this.update_in(cx, |s, window, cx| match read {
                Ok((text, hash)) if s.path == path => s.apply_reload(text, hash, window, cx),
                Ok(_) => {}
                Err(e) => s.fail(format!("{path}: {e}"), cx),
            });
        }));
    }

    /// Conflict action: overwrite disk unconditionally with the local buffer.
    pub(super) fn keep_mine(&mut self, cx: &mut Context<Self>) {
        let (rev, text) = self.snapshot(cx);
        let path = self.path.clone();
        self.store
            .update(cx, |s, cx| s.force_save(&path, rev, text, cx))
            .detach();
    }
}

/// Map `old_caret` in `old_text` onto the nearest valid char boundary at the same `(line, col)` in `new_text`.
fn remap_caret(old_text: &str, old_caret: usize, new_text: &str) -> usize {
    let clamped = old_text.floor_char_boundary(old_caret.min(old_text.len()));
    let prefix = &old_text[..clamped];
    let line_idx = prefix.bytes().filter(|&b| b == b'\n').count();
    let col_bytes = prefix
        .rsplit_once('\n')
        .map_or(prefix.len(), |(_, tail)| tail.len());
    let mut offset = 0;
    for (i, line) in new_text.split('\n').enumerate() {
        if i == line_idx {
            let col = line.floor_char_boundary(col_bytes.min(line.len()));
            return offset + col;
        }
        offset += line.len() + 1;
    }
    new_text.len()
}
