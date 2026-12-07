//! Coordinated file operations across disk, DocumentStore, live Notebooks, open windows, and links.
use super::dashboard::Dashboard;
use super::frame::{Frame, Shown};
use super::history::{Listing, Screen};
use super::notebook_page::NotebookPage;
use super::registry::{
    all_live_shells, bin, forget_under, listed, live_notebooks, live_shell_at, moved, store,
};
use super::shown;
use gpui::{App, AppContext, AsyncApp, Context, Entity, Task, Window};
use runtime::CanonicalPath;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Create a new untitled note in `dir` (with a matching `#+title:` line) and record it in the live index.
pub(super) fn create_note(
    root: PathBuf,
    dir: PathBuf,
    cx: &mut App,
) -> Task<Result<PathBuf, String>> {
    let made = runtime::spawn_io(cx, move || {
        let (path, content) = runtime::create_untitled_note(&dir).map_err(|e| e.to_string())?;
        let canon = CanonicalPath::resolve(&path).map_err(|e| e.to_string())?;
        Ok::<_, String>((canon, content))
    });
    cx.spawn(async move |cx| {
        let (canon, content) = made.await?;
        cx.update(|cx| {
            for nb in live_notebooks(cx) {
                if nb.read(cx).root() == root || canon.as_path().starts_with(nb.read(cx).root()) {
                    nb.update(cx, |n, cx| _ = n.update_from_text(&canon, &content, cx));
                }
            }
        });
        Ok(canon.into_path_buf())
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

/// Rename a note by its displayed title: updates `#+title:` if titled (and syncs the file name when
/// the file stem matched the old title), or renames the file if untitled. Works on open notes too.
pub(super) fn rename_note(
    root: PathBuf,
    path: PathBuf,
    new_title: String,
    cx: &mut App,
) -> Task<Result<PathBuf, String>> {
    let new_title = new_title.trim().to_owned();
    if new_title.is_empty() {
        return Task::ready(Err("A name cannot be empty.".into()));
    }
    if new_title.contains(['\n', '\r']) {
        return Task::ready(Err("A name must be one line.".into()));
    }
    cx.spawn(async move |cx| rename_note_async(root, path, new_title, cx).await)
}

async fn rename_note_async(
    root: PathBuf,
    path: PathBuf,
    new_title: String,
    cx: &mut AsyncApp,
) -> Result<PathBuf, String> {
    let open = cx.update(|cx| {
        let shell = live_shell_at(&path, cx);
        let leased = shell.as_ref().is_some_and(|s| s.read(cx).is_leased(cx));
        let text = shell
            .as_ref()
            .map(|s| s.read(cx).page.read(cx).text().to_owned());
        (shell, leased, text)
    });
    let (shell, leased, live_text) = open;
    if leased {
        return Err("Close the open popup in the note first.".into());
    }
    let text = match live_text {
        Some(t) => t,
        None => {
            let p = path.clone();
            cx.update(|cx| runtime::spawn_io(cx, move || std::fs::read_to_string(&p)))
                .await
                .map_err(|e| e.to_string())?
        }
    };
    let Some(old_title) = notebook::explicit_title_in(&text) else {
        let next = notebook::renamed_path(&path, &new_title, true)?;
        if next == path {
            return Ok(path);
        }
        move_path_async(root, path, next.clone(), cx).await?;
        return Ok(next);
    };
    let old_stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let synced_target = if notebook::stem_matches_title(&old_stem, &old_title) {
        planned_synced_path(&path, &new_title)?
    } else {
        None
    };
    if let Some(ref target) = synced_target {
        let (f, t) = (path.clone(), target.clone());
        cx.update(|cx| runtime::spawn_io(cx, move || check_no_collision(&f, &t)))
            .await?;
    }
    apply_title_update(&root, &path, shell, &new_title, cx).await?;
    if let Some(next) = synced_target {
        move_path_async(root, path, next.clone(), cx).await?;
        Ok(next)
    } else {
        cx.update(refresh_dashboards);
        Ok(path)
    }
}

fn planned_synced_path(path: &Path, new_title: &str) -> Result<Option<PathBuf>, String> {
    let Some(stem) = notebook::sanitize_filename(new_title) else {
        return Ok(None);
    };
    let next = notebook::renamed_path(path, &stem, true)?;
    Ok((next != path).then_some(next))
}

fn check_no_collision(from: &Path, to: &Path) -> Result<(), String> {
    let same = from.to_string_lossy().to_lowercase() == to.to_string_lossy().to_lowercase();
    if to.exists() && !same {
        let name = to
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        return Err(format!("{name} is there already"));
    }
    Ok(())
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
    if let Some(text) = updated {
        let canon = CanonicalPath::from_resolved(path.to_path_buf());
        let root = root.to_path_buf();
        cx.update(|cx| {
            for nb in live_notebooks(cx) {
                if nb.read(cx).root() == root || path.starts_with(nb.read(cx).root()) {
                    nb.update(cx, |n, cx| _ = n.update_from_text(&canon, &text, cx));
                }
            }
        });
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
            cx.update(|cx| {
                for (path, text) in rewritten {
                    let canon = CanonicalPath::from_resolved(path);
                    for nb in live_notebooks(cx) {
                        if canon.as_path().starts_with(nb.read(cx).root()) {
                            nb.update(cx, |n, cx| _ = n.update_from_text(&canon, &text, cx));
                        }
                    }
                }
            });
        }
    }
    Ok(())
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
                let tree = page.read(cx).tree.clone();
                tree.update(cx, |t, cx| t.on_path_moved(from, to, cx));
            }
            Shown::Dashboard(_) => {}
        }
        for tree in self.drawer.all_trees() {
            tree.update(cx, |t, cx| t.on_path_moved(from, to, cx));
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
        let affected = matches!(
            &self.shown,
            Shown::Note(shell) if shell.read(cx).path.as_path().starts_with(path)
        );
        if affected {
            let is_listed = listed(cx).iter().any(|r| r == root);
            let (shown, screen) = if is_listed {
                let listing = Listing {
                    root: root.to_path_buf(),
                    tree: true,
                    ..Listing::default()
                };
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
