use super::notebook_commands::Row;
use super::notebook_tree::NotebookTree;
use gpui::{App, Context};
use notebook::Index;
use runtime::Move;
use std::path::PathBuf;
use std::sync::Arc;
use ui_kit::Moves;

impl NotebookTree {
    pub(super) fn drop_into(&self, id: &str, into: Option<&str>) -> Option<(PathBuf, PathBuf)> {
        let from = self.row(id)?.path().clone();
        let dir = match into.map(|i| self.row(i)) {
            None => self.folder.clone(),
            Some(Some(Row::Folder(dir))) => dir,
            Some(_) => return None,
        };
        Some((from, dir))
    }

    pub(super) fn offered(&self, id: &str, into: Option<&str>, cx: &App) -> bool {
        let Some((from, dir)) = self.drop_into(id, into) else {
            return false;
        };
        matches!(
            runtime::check_move(&from, &dir, &self.here(cx)),
            Move::Ok(_) | Move::Clash { .. }
        )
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
