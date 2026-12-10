use super::files;
use super::notebook_commands::Row;
use super::notebook_tree::NotebookTree;
use gpui::{App, AsyncWindowContext, Context, Global, PromptLevel, Task, WeakEntity, Window};
use notebook::PathChange;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
struct Clip {
    row: Row,
    root: PathBuf,
    cut: bool,
}

#[derive(Default)]
pub(super) struct Held(Option<Clip>);

impl Global for Held {}

fn held(cx: &App) -> Option<Clip> {
    cx.try_global::<Held>().and_then(|h| h.0.clone())
}

pub(super) fn holds(cx: &App) -> bool {
    held(cx).is_some()
}

pub(super) fn let_go(cx: &mut App) {
    cx.set_global(Held(None));
}

pub(super) fn follow(change: PathChange, cx: &mut App) {
    let Some(mut clip) = held(cx) else {
        return;
    };
    let kept = change.follow(clip.row.path_mut()) && change.follow(&mut clip.root);
    cx.set_global(Held(kept.then_some(clip)));
}

#[derive(Clone, Copy, PartialEq)]
enum Choice {
    Free,
    KeepBoth,
    Replace,
    Rename,
}

const ANSWERS: [&str; 4] = ["Keep both", "Replace", "Rename", "Cancel"];

struct Seen {
    there: bool,
    taken: bool,
    folder: bool,
    free: Option<PathBuf>,
}

impl NotebookTree {
    pub(super) fn hold(&mut self, id: &str, cut: bool, cx: &mut Context<Self>) {
        if let Some(row) = self.row(id) {
            let root = self.root.clone();
            cx.set_global(Held(Some(Clip { row, root, cut })));
        }
    }

    pub(super) fn mark_cut(&mut self, cx: &mut Context<Self>) {
        let cut = held(cx).filter(|c| c.cut && c.root == self.root);
        let cut = cut.map(|c| self.id(&c.row));
        self.list.update(cx, |l, cx| l.set_cut(cut, cx));
    }

    pub(super) fn paste(
        &mut self,
        into: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(clip) = held(cx) else {
            return;
        };
        if clip.root != self.root {
            return self.fail("Paste it in the notebook it came from.".into(), cx);
        }
        let dir = match into.and_then(|id| self.row(id)) {
            Some(Row::Folder(dir)) => dir,
            Some(Row::Note(note)) => note.parent().map_or(self.inbox.clone(), Path::to_path_buf),
            None => self.inbox.clone(),
        };
        let Some(name) = clip
            .row
            .path()
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
        else {
            return;
        };
        let (from, to, cut) = (clip.row.path().clone(), dir.join(&name), clip.cut);
        let beside = to == from && !cut;
        if dir.starts_with(&from) || (from.starts_with(&to) && !beside) {
            return;
        }
        let (f, t) = (from.clone(), to.clone());
        let seen = runtime::spawn_io(cx, move || Seen {
            there: f.exists(),
            taken: t.exists(),
            folder: f.is_dir(),
            free: runtime::free_name(&dir, &f).ok(),
        });
        cx.spawn_in(window, async move |this, cx| {
            let seen = seen.await;
            if !seen.there {
                _ = this.update(cx, |p, cx| {
                    let_go(cx);
                    p.fail(format!("{name} is no longer there to paste."), cx)
                });
                return;
            }
            let choice = match (seen.taken, beside) {
                (false, _) => Choice::Free,
                (true, true) => Choice::KeepBoth,
                (true, false) => match ask(&name, &this, cx).await {
                    Some(choice) => choice,
                    None => return,
                },
            };
            _ = this.update(cx, |p, cx| p.place(from, to, cut, seen, choice, cx));
        })
        .detach();
    }

    fn place(
        &mut self,
        from: PathBuf,
        to: PathBuf,
        cut: bool,
        seen: Seen,
        choice: Choice,
        cx: &mut Context<Self>,
    ) {
        let moved_to = match (cut, choice) {
            (false, _) => None,
            (true, Choice::KeepBoth | Choice::Rename) => match seen.free {
                Some(free) => Some(free),
                None => return self.fail("Found no free name to paste it under.".into(), cx),
            },
            (true, Choice::Free | Choice::Replace) => Some(to.clone()),
        };
        let root = self.root.clone();
        let replace =
            (choice == Choice::Replace).then(|| files::trash_path(root.clone(), to.clone(), cx));
        let dir = to.parent().map(Path::to_path_buf).unwrap_or_default();
        let task: Task<Result<PathBuf, String>> = cx.spawn(async move |_, cx| {
            if let Some(replace) = replace {
                replace.await?;
            }
            match moved_to {
                Some(to) => {
                    let (f, t) = (from, to.clone());
                    let spot = files::Spot::Exact(t);
                    let moved = cx.update(|cx| files::move_path(root, f, spot, cx)).await;
                    moved.map_err(|e| e.to_string())
                }
                None => {
                    let spot = files::Spot::Free(dir);
                    let copied = cx.update(|cx| files::copy_path(root, from, spot, cx)).await;
                    copied.map_err(|e| e.to_string())
                }
            }
        });
        self.after_path(
            task,
            move |p, to, cx| {
                if cut {
                    let_go(cx);
                }
                let row = if seen.folder {
                    Row::Folder(to)
                } else {
                    Row::Note(to)
                };
                p.reveal = Some(p.id(&row));
                p.edit_revealed = choice == Choice::Rename;
                p.show(cx);
            },
            cx,
        );
    }
}

async fn ask(
    name: &str,
    this: &WeakEntity<NotebookTree>,
    cx: &mut AsyncWindowContext,
) -> Option<Choice> {
    let answer = this
        .update_in(cx, |_, window, cx| {
            let asked = format!("{name} is there already");
            let detail = "Replace puts the one there in the trash.";
            window.prompt(PromptLevel::Warning, &asked, Some(detail), &ANSWERS, cx)
        })
        .ok()?;
    match answer.await {
        Ok(0) => Some(Choice::KeepBoth),
        Ok(1) => Some(Choice::Replace),
        Ok(2) => Some(Choice::Rename),
        _ => None,
    }
}
