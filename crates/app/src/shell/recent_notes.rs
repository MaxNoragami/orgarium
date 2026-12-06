//! The recent notes: read at launch, kept as notes open, move, and leave, and written in the background.
use super::registry::{Notebooks, notebooks_mut};
use gpui::App;
use runtime::{CanonicalPath, RecentNotes, RecentWriter};
use std::path::{Path, PathBuf};

/// The recent notes in the state folder, with a writer, or none if the list does not read, which is reported.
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

/// Take `recent` as the recent notes, kept by its writer from now on.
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

/// `path` opened at `caret`: it goes first in the recent notes.
pub(super) fn opened(path: &CanonicalPath, caret: usize, cx: &mut App) {
    edit_recent(cx, |list| list.opened(path.as_path(), caret));
}

/// `path` left, or saved, at `caret`: it keeps its place in the recent notes.
pub(super) fn left(path: &CanonicalPath, caret: usize, cx: &mut App) {
    edit_recent(cx, |list| list.left(path.as_path(), caret));
}

/// `from` moved to `to`: the recent notes there follow it.
pub(super) fn moved(from: &Path, to: &Path, cx: &mut App) {
    edit_recent(cx, |list| list.moved(from, to));
}

/// `path` went to the trash: the recent notes there leave the list.
pub(super) fn forget_under(path: &Path, cx: &mut App) {
    edit_recent(cx, |list| _ = list.remove_under(path));
}

/// Take `path` off the recent notes.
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
