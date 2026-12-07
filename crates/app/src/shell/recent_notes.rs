//! The recent notes list, kept in the registry.
use super::registry::{Notebooks, notebooks_mut};
use gpui::App;
use runtime::{CanonicalPath, RecentNotes, RecentWriter};
use std::path::{Path, PathBuf};

/// Reads the recent list. On a read error it reports it and returns no writer, so the file is not overwritten.
pub fn read_recent() -> (RecentNotes, Option<RecentWriter>) {
    let Some(file) = runtime::default_recent_path() else {
        return Default::default();
    };
    read_recent_in(file)
}

fn read_recent_in(file: PathBuf) -> (RecentNotes, Option<RecentWriter>) {
    match runtime::load_recent(&file) {
        Ok(list) => (list, Some(RecentWriter::new(file))),
        Err(e) => {
            crate::report(format_args!("{}: {e}", file.display()));
            Default::default()
        }
    }
}

pub fn set_recent(recent: (RecentNotes, Option<RecentWriter>), cx: &mut App) {
    if let Some(n) = notebooks_mut(cx) {
        (n.recent, n.recent_writer) = recent;
    }
}

#[cfg(test)]
pub(super) fn set_recent_file_for_test(file: PathBuf, cx: &mut App) {
    set_recent(read_recent_in(file), cx);
}

/// The recent notes, newest first.
pub(super) fn recent(cx: &App) -> RecentNotes {
    cx.try_global::<Notebooks>()
        .map(|n| n.recent.clone())
        .unwrap_or_default()
}

/// The caret `path` was left at, if the recent notes have it.
pub fn caret_of(path: &CanonicalPath, cx: &App) -> Option<usize> {
    cx.try_global::<Notebooks>()?
        .recent
        .caret_of(path.as_path())
}

/// Moves `path` to the front, at `caret`.
pub(super) fn opened(path: &CanonicalPath, caret: usize, cx: &mut App) {
    edit_recent(cx, |list| list.opened(path.as_path(), caret));
    cx.defer(super::files::refresh_dashboards);
}

/// Updates `path`'s caret without reordering.
pub(super) fn left(path: &CanonicalPath, caret: usize, cx: &mut App) {
    edit_recent(cx, |list| list.left(path.as_path(), caret));
}

pub(super) fn moved(from: &Path, to: &Path, cx: &mut App) {
    edit_recent(cx, |list| list.moved(from, to));
}

pub(super) fn forget_under(path: &Path, cx: &mut App) {
    edit_recent(cx, |list| _ = list.remove_under(path));
}

pub(super) fn forget(path: &Path, cx: &mut App) {
    edit_recent(cx, |list| _ = list.remove(path));
}

fn edit_recent(cx: &mut App, edit: impl FnOnce(&mut RecentNotes)) {
    let bg = cx.background_executor().clone();
    let Some(n) = notebooks_mut(cx) else {
        return;
    };
    edit(&mut n.recent);
    if let Some(writer) = n.recent_writer.as_mut() {
        writer.enqueue(n.recent.0.clone(), &bg);
    }
}
