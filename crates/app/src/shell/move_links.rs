use super::registry::{all_live_shells, live_notebooks};
use gpui::{App, Entity};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub(super) struct RewriteSnapshot {
    pub open_shells: Vec<(PathBuf, Entity<super::Shell>)>,
    pub closed_pairs: Vec<(PathBuf, PathBuf)>,
}

pub(super) fn snapshot_for_rewrite(
    root: &Path,
    from: &Path,
    to: &Path,
    cx: &App,
) -> RewriteSnapshot {
    let open_shells: Vec<(PathBuf, Entity<super::Shell>)> = all_live_shells(cx)
        .into_iter()
        .filter_map(|(_, s)| {
            let p = s.read(cx).path.as_path().to_path_buf();
            p.starts_with(root).then_some((p, s))
        })
        .collect();
    let open_set: HashSet<PathBuf> = open_shells.iter().map(|(p, _)| p.clone()).collect();
    let mut closed_pairs = Vec::new();
    for nb in live_notebooks(cx) {
        if nb.read(cx).root() == root {
            let snap = nb.read(cx).snapshot();
            for n in snap.notes().iter().filter(|n| !n.heading) {
                if !open_set.contains(&n.path) {
                    let new_path =
                        notebook::remap_path(&n.path, from, to).unwrap_or_else(|| n.path.clone());
                    closed_pairs.push((n.path.clone(), new_path));
                }
            }
            break;
        }
    }
    RewriteSnapshot {
        open_shells,
        closed_pairs,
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
