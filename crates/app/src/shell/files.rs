//! Coordinated file operations across disk, DocumentStore, live Notebooks, open windows, and links.
use super::dashboard::Dashboard;
use super::frame::{Frame, Shown};
use super::history::{Listing, Screen};
use super::notebook_page::NotebookPage;
use super::registry::{
    all_live_shells, bin, forget_under, live_notebooks, live_shell_at, moved, roots, store,
};
use super::shown;
use super::tabs::Key;
use gpui::{App, AppContext, AsyncApp, Context, Entity, Task, Window};
use runtime::CanonicalPath;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub(super) fn name_new_note(
    root: PathBuf,
    dir: PathBuf,
    raw: &str,
    cx: &mut App,
) -> Option<Task<Result<PathBuf, String>>> {
    let name = raw.trim();
    (!name.is_empty()).then(|| create_named_note(root, dir, name.to_owned(), cx))
}

/// Create a new note named `name` in `dir` (with a matching `#+title:` line) and record it in the live index.
fn create_named_note(
    root: PathBuf,
    dir: PathBuf,
    name: String,
    cx: &mut App,
) -> Task<Result<PathBuf, String>> {
    let made = runtime::spawn_io(cx, move || {
        let (path, text) = runtime::create_named_note(&dir, &name)?;
        let below_title = text.find('\n').map_or(text.len(), |at| at + 1);
        let canon = CanonicalPath::resolve(&path).map_err(|e| e.to_string())?;
        Ok::<_, String>((canon, below_title))
    });
    cx.spawn(async move |cx| {
        let (canon, caret) = made.await?;
        cx.update(|cx| super::registry::opened(&canon, caret, cx));
        let path = canon.into_path_buf();
        refresh_indexed(Some(&root), vec![path.clone()], cx).await;
        Ok(path)
    })
}

/// Create a new folder in `dir` and record it in the live index immediately.
pub(super) fn create_folder(
    root: PathBuf,
    dir: PathBuf,
    cx: &mut App,
) -> Task<Result<PathBuf, String>> {
    let made = runtime::spawn_io(cx, move || {
        runtime::create_folder(&dir).map_err(|e| e.to_string())
    });
    cx.spawn(async move |cx| {
        let path = made.await?;
        cx.update(|cx| {
            for nb in live_notebooks(cx) {
                if nb.read(cx).root() == root || path.starts_with(nb.read(cx).root()) {
                    nb.update(cx, |n, cx| _ = n.record_folder(path.clone(), cx));
                }
            }
        });
        Ok(path)
    })
}

/// Set or insert `#+title:` for a note without renaming its file on disk. Works on open and closed notes.
pub(super) fn rename_title(
    root: PathBuf,
    path: PathBuf,
    new_title: String,
    cx: &mut App,
) -> Task<Result<PathBuf, String>> {
    let new_title = new_title.trim().to_owned();
    if new_title.is_empty() {
        return Task::ready(Err("A title cannot be empty.".into()));
    }
    if new_title.contains(['\n', '\r']) {
        return Task::ready(Err("A title must be one line.".into()));
    }
    cx.spawn(async move |cx| rename_title_async(root, path, new_title, cx).await)
}

async fn rename_title_async(
    root: PathBuf,
    path: PathBuf,
    new_title: String,
    cx: &mut AsyncApp,
) -> Result<PathBuf, String> {
    let (shell, leased) = cx.update(|cx| {
        let shell = live_shell_at(&path, cx);
        let leased = shell.as_ref().is_some_and(|s| s.read(cx).is_leased(cx));
        (shell, leased)
    });
    if leased {
        return Err("Close the open popup in the note first.".into());
    }
    apply_title_update(&root, &path, shell, &new_title, cx).await?;
    cx.update(refresh_dashboards);
    Ok(path)
}

async fn apply_title_update(
    root: &Path,
    path: &Path,
    shell: Option<Entity<super::Shell>>,
    new_title: &str,
    cx: &mut AsyncApp,
) -> Result<(), String> {
    if let Some(shell) = shell {
        cx.update(|cx| {
            let page = shell.read(cx).page.clone();
            let edits = notebook::set_title_edits(page.read(cx).text(), new_title);
            if !edits.is_empty() {
                page.update(cx, |p, cx| p.apply_edits(&edits, cx));
                let doc = page.read(cx).editor.note.doc().clone();
                let canon = shell.read(cx).path.clone();
                shell.update(cx, |s, cx| {
                    s.last_title = s.title(cx);
                    s.notebook
                        .update(cx, |nb, cx| _ = nb.update_from_doc(&canon, &doc, cx));
                    cx.notify();
                });
            }
        });
        return Ok(());
    }
    let (p, t) = (path.to_path_buf(), new_title.to_owned());
    let updated = cx
        .update(|cx| runtime::spawn_io(cx, move || runtime::rewrite_closed_title(&p, &t)))
        .await
        .map_err(|e| e.to_string())?;
    if updated.is_some() {
        refresh_indexed(Some(root), vec![path.to_path_buf()], cx).await;
    }
    Ok(())
}

/// Rename a file or folder on disk without changing `#+title:`, rewriting `file:` links and rebinding open windows.
pub(super) fn rename_file(
    root: PathBuf,
    path: PathBuf,
    new_name: String,
    is_note: bool,
    cx: &mut App,
) -> Task<Result<PathBuf, String>> {
    let next = match notebook::renamed_path(&path, &new_name, is_note) {
        Ok(to) if to == path => return Task::ready(Ok(path)),
        Ok(to) => to,
        Err(e) => return Task::ready(Err(e)),
    };
    cx.spawn(async move |cx| {
        move_path_async(root, path, next.clone(), cx).await?;
        Ok(next)
    })
}

/// Move a note or folder from `from` to `to`, handling open notes, index, history, recent notes, and `file:` links.
pub(super) fn move_path(
    root: PathBuf,
    from: PathBuf,
    to: PathBuf,
    cx: &mut App,
) -> Task<Result<(), String>> {
    if from == to {
        return Task::ready(Ok(()));
    }
    cx.spawn(async move |cx| move_path_async(root, from, to, cx).await)
}

async fn move_path_async(
    root: PathBuf,
    from: PathBuf,
    to: PathBuf,
    cx: &mut AsyncApp,
) -> Result<(), String> {
    let open_under = cx.update(|cx| store(cx).read(cx).open_paths_under(&from));
    if !open_under.is_empty() {
        let flush = cx.update(|cx| {
            store(cx).update(cx, |s, cx| s.flush(open_under.clone(), false, true, cx))
        });
        flush
            .await
            .map_err(|(_, e)| format!("Could not save open note before moving: {e}"))?;
    }
    let RewriteSnapshot {
        open_shells,
        closed_pairs,
    } = cx.update(|cx| snapshot_for_rewrite(&root, &from, &to, cx));
    let (f, t) = (from.clone(), to.clone());
    cx.update(|cx| runtime::spawn_io(cx, move || runtime::rename_no_overwrite(&f, &t)))
        .await
        .map_err(|e| e.to_string())?;
    let home = shown::home();
    cx.update(|cx| {
        store(cx).update(cx, |s, cx| _ = s.rebind_under(&from, &to, cx));
        for nb in live_notebooks(cx) {
            nb.update(cx, |n, cx| _ = n.record_moved(&from, &to, cx));
        }
        moved(&from, &to, cx);
        notify_path_moved(&from, &to, cx);
        rewrite_open_links(&open_shells, &from, &to, home.as_deref(), cx);
        refresh_dashboards(cx);
    });
    if !closed_pairs.is_empty() {
        let (f, t, h) = (from.clone(), to.clone(), home);
        let rewritten = cx
            .update(|cx| {
                runtime::spawn_io(cx, move || {
                    runtime::rewrite_closed_links(closed_pairs, &f, &t, h.as_deref())
                })
            })
            .await;
        if !rewritten.is_empty() {
            let paths = rewritten.into_iter().map(|(p, _)| p).collect();
            refresh_indexed(None, paths, cx).await;
        }
    }
    Ok(())
}

/// Queue disk-written `paths` through the serialized refresh pipeline of every covering live notebook.
async fn refresh_indexed(root: Option<&Path>, paths: Vec<PathBuf>, cx: &mut AsyncApp) {
    let waiters: Vec<_> = cx.update(|cx| {
        live_notebooks(cx)
            .into_iter()
            .filter_map(|nb| {
                let nb_root = nb.read(cx).root().to_path_buf();
                let hits: Vec<_> = paths
                    .iter()
                    .filter(|p| root == Some(nb_root.as_path()) || p.starts_with(&nb_root))
                    .cloned()
                    .collect();
                (!hits.is_empty()).then(|| {
                    nb.update(cx, |n, cx| {
                        n.refresh_paths(hits, cx);
                        n.when_refreshed(cx)
                    })
                })
            })
            .collect()
    });
    for w in waiters {
        w.await;
    }
}

struct RewriteSnapshot {
    open_shells: Vec<(PathBuf, Entity<super::Shell>)>,
    closed_pairs: Vec<(PathBuf, PathBuf)>,
}

fn snapshot_for_rewrite(root: &Path, from: &Path, to: &Path, cx: &App) -> RewriteSnapshot {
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

fn rewrite_open_links(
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

/// Move a note or folder to the trash, even if open: navigates affected windows away and cleans up store/index/recent.
pub(super) fn trash_path(root: PathBuf, path: PathBuf, cx: &mut App) -> Task<Result<(), String>> {
    cx.spawn(async move |cx| {
        let open_under = cx.update(|cx| store(cx).read(cx).open_paths_under(&path));
        if !open_under.is_empty() {
            let leased = cx.update(|cx| {
                let s = store(cx);
                let st = s.read(cx);
                open_under.iter().any(|p| st.is_leased(p))
            });
            if leased {
                return Err("Close the open popup in the note first.".into());
            }
            let flush = cx.update(|cx| {
                store(cx).update(cx, |s, cx| s.flush(open_under.clone(), false, true, cx))
            });
            let _ = flush.await;
        }
        let (p, test_bin) = (path.clone(), cx.update(|cx| bin(cx)));
        cx.update(|cx| runtime::spawn_io(cx, move || runtime::to_trash(&p, test_bin.as_deref())))
            .await?;
        cx.update(|cx| {
            store(cx).update(cx, |s, _| _ = s.discard_under(&path));
            for nb in live_notebooks(cx) {
                nb.update(cx, |n, cx| _ = n.record_removed(&path, cx));
            }
            forget_under(&path, cx);
            notify_path_removed(&path, &root, cx);
            refresh_dashboards(cx);
        });
        Ok(())
    })
}

/// Broadcast a moved path to every open window (history, open note, notebook pages, drawers).
fn notify_path_moved(from: &Path, to: &Path, cx: &mut App) {
    for w in cx.windows() {
        if let Some(frame) = w.downcast::<Frame>() {
            let _ = frame.update(cx, |f, window, cx| f.on_path_moved(from, to, window, cx));
        }
    }
}

/// Broadcast a trashed path to every open window, navigating affected windows cleanly away.
fn notify_path_removed(path: &Path, root: &Path, cx: &mut App) {
    for w in cx.windows() {
        if let Some(frame) = w.downcast::<Frame>() {
            let _ = frame.update(cx, |f, window, cx| {
                f.on_path_removed(path, root, window, cx)
            });
        }
    }
}

/// Refresh every open Dashboard screen and Home drawer so recent notes stay live.
pub(super) fn refresh_dashboards(cx: &mut App) {
    for w in cx.windows() {
        if let Some(frame) = w.downcast::<Frame>() {
            let _ = frame.update(cx, |f, _, cx| f.refresh_home(cx));
        }
    }
}

impl Frame {
    pub(super) fn on_path_moved(
        &mut self,
        from: &Path,
        to: &Path,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.history.moved(from, to);
        match &self.shown {
            Shown::Note(shell) => shell.update(cx, |s, cx| s.on_path_moved(from, to, cx)),
            Shown::Notebook(page) => {
                if let Some(tree) = page.read(cx).tree.clone() {
                    tree.update(cx, |t, cx| t.on_path_moved(from, to, cx));
                }
            }
            Shown::Dashboard(_) => {}
        }
        for tree in self.drawer.all_trees() {
            tree.update(cx, |t, cx| t.on_path_moved(from, to, cx));
        }
        for note in self.drawer.left_on_note.values_mut() {
            if let Some(next) = notebook::remap_path(note, from, to) {
                *note = next;
            }
        }
        cx.notify();
    }

    pub(super) fn on_path_removed(
        &mut self,
        path: &Path,
        root: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.history.forget_under(path);
        self.drawer.left_on_note.retain(|_, n| !n.starts_with(path));
        let affected = matches!(
            &self.shown,
            Shown::Note(shell) if shell.read(cx).path.as_path().starts_with(path)
        );
        if affected {
            let is_listed = roots(cx).iter().any(|r| r == root);
            let (shown, screen) = if is_listed {
                let listing = Listing::of(Key::Notebook(root.to_path_buf()));
                let page = cx.new(|cx| NotebookPage::new(listing.clone(), window, cx));
                (Shown::Notebook(page), Screen::Notebook(listing))
            } else {
                let dash = cx.new(|cx| Dashboard::new(window, cx));
                (Shown::Dashboard(dash), Screen::Dashboard)
            };
            self.replace_shown(shown, screen, window, cx);
        }
        cx.notify();
    }

    pub(super) fn refresh_home(&mut self, cx: &mut Context<Self>) {
        if let Shown::Dashboard(d) = &self.shown {
            d.update(cx, |d, cx| d.refresh(cx));
        }
        if let Some(home) = self.drawer.home_entity() {
            home.update(cx, |d, cx| d.refresh(cx));
        }
    }
}
