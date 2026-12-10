use super::notebook_commands::Row;
use super::notebook_tree::NotebookTree;
use super::paste::{How, Put};
use gpui::{App, Context, Entity, Window};
use notebook::Index;
use runtime::{Move, Moving, Notebook};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use ui_kit::Moves;

impl NotebookTree {
    fn drop_into(&self, id: &str, into: Option<&str>) -> Option<(Row, PathBuf)> {
        let row = self.row(id)?;
        let dir = match into.map(|i| self.row(i)) {
            None => self.folder.clone(),
            Some(Some(Row::Folder(dir))) => dir,
            Some(_) => return None,
        };
        Some((row, dir))
    }

    pub(super) fn offered(&self, id: &str, into: Option<&str>, cx: &App) -> bool {
        let Some((row, dir)) = self.drop_into(id, into) else {
            return false;
        };
        matches!(
            self.answer(row.path(), &dir, How::Drag, self.notebook(), cx),
            Move::Ok(_) | Move::Clash { .. }
        )
    }

    pub(super) fn move_row(
        &mut self,
        id: &str,
        into: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((row, dir)) = self.drop_into(id, into) {
            let how = How::Drag;
            let notebook = self.notebook().clone();
            let put = Put {
                row,
                notebook,
                dir,
                how,
            };
            self.put(put, window, cx);
        }
    }

    pub(super) fn answer(
        &self,
        from: &Path,
        dir: &Path,
        how: How,
        notebook: &Entity<Notebook>,
        cx: &App,
    ) -> Move {
        let (from_index, to_index) = (notebook.read(cx).snapshot(), self.here(cx));
        runtime::check_move(Moving {
            from,
            dir,
            kind: how.kind(),
            from_index: &from_index,
            to_index: &to_index,
        })
    }

    pub(super) fn here(&self, cx: &App) -> Arc<Index> {
        self.notebook().read(cx).snapshot()
    }

    pub(super) fn moves(&self, cx: &mut Context<Self>) -> Option<Moves> {
        let this = cx.weak_entity();
        self.view.tree.then(|| -> Moves {
            Box::new(move |id, into, cx| {
                this.upgrade()
                    .is_some_and(|t| t.read(cx).offered(id, into, cx))
            })
        })
    }
}
