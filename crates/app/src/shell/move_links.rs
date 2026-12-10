use super::registry::{all_live_shells, live_notebooks};
use gpui::{App, Entity};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub(super) type OpenShells = Vec<(PathBuf, Entity<super::Shell>)>;

pub(super) struct RewriteSnapshot {
    open_shells: OpenShells,
    closed: Vec<PathBuf>,
}

impl RewriteSnapshot {
    pub(super) fn after(self, from: &Path, to: &Path) -> (OpenShells, Vec<(PathBuf, PathBuf)>) {
        let pair = |p: PathBuf| {
            let next = notebook::remap_path(&p, from, to).unwrap_or_else(|| p.clone());
            (p, next)
        };
        (
            self.open_shells,
            self.closed.into_iter().map(pair).collect(),
        )
    }
}

pub(super) fn snapshot_for_rewrite(root: &Path, cx: &App) -> RewriteSnapshot {
    let open_shells: OpenShells = all_live_shells(cx)
        .into_iter()
        .filter_map(|(_, s)| {
            let p = s.read(cx).path.as_path().to_path_buf();
            p.starts_with(root).then_some((p, s))
        })
        .collect();
    let open_set: HashSet<PathBuf> = open_shells.iter().map(|(p, _)| p.clone()).collect();
    let mut closed = Vec::new();
    for nb in live_notebooks(cx) {
        if nb.read(cx).root() == root {
            let snap = nb.read(cx).snapshot();
            let notes = snap.notes().iter().filter(|n| !n.heading);
            closed.extend(
                notes
                    .filter(|n| !open_set.contains(&n.path))
                    .map(|n| n.path.clone()),
            );
            break;
        }
    }
    RewriteSnapshot {
        open_shells,
        closed,
    }
}

pub(super) fn rewrite_open_links(
    open_shells: &[(PathBuf, Entity<super::Shell>)],
    from: &Path,
    to: &Path,
    home: Option<&Path>,
    cx: &mut App,
) {
    for (old_path, shell) in open_shells {
        let page = shell.read(cx).page.clone();
        let edits = notebook::rewrite_links_edits(page.read(cx).text(), old_path, from, to, home);
        if !edits.is_empty() {
            page.update(cx, |p, cx| p.apply_edits(&edits, cx));
        }
    }
}
