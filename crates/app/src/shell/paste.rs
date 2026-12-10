use super::files::{self, Failed, Spot};
use super::notebook_commands::Row;
use super::notebook_tree::NotebookTree;
use gpui::{
    App, AsyncWindowContext, Context, Entity, Global, PromptLevel, Task, WeakEntity, Window,
};
use notebook::PathChange;
use runtime::{Kind, Lands, Links, Move, Notebook};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
struct Clip {
    row: Row,
    notebook: Entity<Notebook>,
    hold: Hold,
}

impl Clip {
    fn came_from(&self, tree: &NotebookTree, cx: &App) -> bool {
        self.notebook.read(cx).root() == tree.root
    }
}

#[derive(Default)]
pub(super) struct Held(Option<Clip>);

impl Global for Held {}

fn held(cx: &App) -> Option<Clip> {
    cx.try_global::<Held>().and_then(|h| h.0.clone())
}

pub(super) fn let_go(cx: &mut App) {
    cx.set_global(Held(None));
}

pub(super) fn keep_if_tracked(roots: &[PathBuf], cx: &mut App) {
    let gone = held(cx).is_some_and(|c| !roots.iter().any(|r| r == c.notebook.read(cx).root()));
    if gone {
        let_go(cx);
    }
}

pub(super) fn follow(change: PathChange, cx: &mut App) {
    let Some(mut clip) = held(cx) else {
        return;
    };
    let kept = change.follow(clip.row.path_mut());
    cx.set_global(Held(kept.then_some(clip)));
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Hold {
    Cut,
    Copy,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum How {
    Drag,
    Cut,
    Copy,
}

impl From<Hold> for How {
    fn from(hold: Hold) -> How {
        match hold {
            Hold::Cut => How::Cut,
            Hold::Copy => How::Copy,
        }
    }
}

impl How {
    pub(super) fn kind(self) -> Kind {
        match self {
            How::Drag | How::Cut => Kind::Move,
            How::Copy => Kind::Copy,
        }
    }
}

pub(super) struct Put {
    pub row: Row,
    pub notebook: Entity<Notebook>,
    pub dir: PathBuf,
    pub how: How,
}

#[derive(Clone, Copy, PartialEq)]
enum Choice {
    KeepBoth,
    Replace,
    Rename,
}

impl NotebookTree {
    pub(super) fn hold(&mut self, id: &str, hold: Hold, cx: &mut Context<Self>) {
        if let Some(row) = self.row(id) {
            let notebook = self.notebook().clone();
            cx.set_global(Held(Some(Clip {
                row,
                notebook,
                hold,
            })));
        }
    }

    pub(super) fn mark_cut(&mut self, cx: &mut Context<Self>) {
        let cut = held(cx).filter(|c| c.hold == Hold::Cut && c.came_from(self, cx));
        let cut = cut.map(|c| self.id(&c.row));
        self.list.update(cx, |l, cx| l.set_cut(cut, cx));
    }

    fn paste_dir(&self, into: Option<&str>) -> PathBuf {
        match into.and_then(|id| self.row(id)) {
            Some(Row::Folder(dir)) => dir,
            Some(Row::Note(note)) => note.parent().map_or(self.inbox.clone(), Path::to_path_buf),
            None => self.inbox.clone(),
        }
    }

    pub(super) fn can_paste(&self, into: Option<&str>, cx: &App) -> bool {
        held(cx).is_some_and(|clip| {
            let dir = self.paste_dir(into);
            let answer = self.answer(clip.row.path(), &dir, clip.hold.into(), &clip.notebook, cx);
            answer != Move::Impossible
        })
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
        if !clip.came_from(self, cx) && !clip.notebook.read(cx).snapshot().is_ready() {
            return self.paste_when_read(into, clip.notebook, window, cx);
        }
        let dir = self.paste_dir(into);
        let put = Put {
            row: clip.row,
            notebook: clip.notebook,
            dir,
            how: clip.hold.into(),
        };
        self.put(put, window, cx);
    }

    pub(super) fn put(&mut self, put: Put, window: &mut Window, cx: &mut Context<Self>) {
        match self.answer(put.row.path(), &put.dir, put.how, &put.notebook, cx) {
            Move::Ok(target) => self.place(
                put,
                files::rewrite_links(),
                Spot::Exact(target),
                None,
                window,
                cx,
            ),
            Move::Clash {
                target,
                can_replace,
            } => self.clash(put, files::rewrite_links(), target, can_replace, window, cx),
            Move::CrossNotebook {
                target,
                breaks,
                lands,
            } => self.cross(put, target, lands, breaks, window, cx),
            Move::NoOp if put.how == How::Cut => let_go(cx),
            Move::NoOp | Move::Impossible => {}
        }
    }

    fn paste_when_read(
        &mut self,
        into: Option<&str>,
        notebook: Entity<Notebook>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let into = into.map(str::to_owned);
        let read = notebook.update(cx, |n, cx| n.when_ready(cx));
        cx.spawn_in(window, async move |this, cx| {
            let read = read.await;
            _ = this.update_in(cx, |p, window, cx| match read {
                true => p.paste(into.as_deref(), window, cx),
                false => p.fail("The notebook it came from could not be read.".into(), cx),
            });
        })
        .detach();
    }

    fn cross(
        &mut self,
        put: Put,
        target: PathBuf,
        lands: Lands,
        breaks: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            if breaks > 0 && !confirm(breaks, put.how, &this, cx).await {
                return;
            }
            _ = this.update_in(cx, |p, window, cx| match lands {
                Lands::Free => {
                    p.place(put, Links::AsWritten, Spot::Exact(target), None, window, cx)
                }
                Lands::Clash { can_replace } => {
                    p.clash(put, Links::AsWritten, target, can_replace, window, cx)
                }
            });
        })
        .detach();
    }

    fn clash(
        &mut self,
        put: Put,
        links: Links,
        target: PathBuf,
        can_replace: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            let Some(choice) = ask(&name(put.row.path()), can_replace, &this, cx).await else {
                return;
            };
            let spot = match choice {
                Choice::Replace => Spot::Exact(target),
                Choice::KeepBoth | Choice::Rename => Spot::Free(put.dir.clone()),
            };
            _ = this.update_in(cx, |p, window, cx| {
                p.place(put, links, spot, Some(choice), window, cx)
            });
        })
        .detach();
    }

    fn place(
        &mut self,
        put: Put,
        links: Links,
        spot: Spot,
        choice: Option<Choice>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (here, there) = (
            self.root.clone(),
            put.notebook.read(cx).root().to_path_buf(),
        );
        let replace = match (&spot, choice) {
            (Spot::Exact(to), Some(Choice::Replace)) => {
                Some(files::trash_path(here.clone(), to.clone(), cx))
            }
            _ => None,
        };
        let (from, how, then) = (put.row.path().clone(), put.how, links.clone());
        let task: Task<Result<PathBuf, Failed>> = cx.spawn(async move |_, cx| {
            if let Some(replace) = replace {
                replace.await?;
            }
            match how {
                How::Copy => {
                    cx.update(|cx| files::copy_path(here, from, spot, links, cx))
                        .await
                }
                How::Drag | How::Cut => {
                    cx.update(|cx| files::move_path(there, from, spot, links, cx))
                        .await
                }
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let done = task.await;
            _ = this.update_in(cx, |p, window, cx| {
                p.placed(put, then, done, choice, window, cx)
            });
        })
        .detach();
    }

    fn placed(
        &mut self,
        put: Put,
        links: Links,
        done: Result<PathBuf, Failed>,
        choice: Option<Choice>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match done {
            Ok(to) => {
                if put.how == How::Cut {
                    let_go(cx);
                }
                self.reveal = Some(self.id(&put.row.at(to)));
                self.edit_revealed = choice == Some(Choice::Rename);
                self.show(cx);
            }
            Err(Failed::Taken { at, .. }) => self.clash(put, links, at, true, window, cx),
            Err(Failed::Gone(_)) => {
                if put.how == How::Cut {
                    let_go(cx);
                }
                self.fail(
                    format!("{} is no longer there to paste.", name(put.row.path())),
                    cx,
                );
            }
            Err(why) => self.fail(why.to_string(), cx),
        }
    }
}

async fn confirm(
    breaks: usize,
    how: How,
    this: &WeakEntity<NotebookTree>,
    cx: &mut AsyncWindowContext,
) -> bool {
    let anyway = match how {
        How::Copy => "Copy anyway",
        How::Drag | How::Cut => "Move anyway",
    };
    let plural = if breaks == 1 { "" } else { "s" };
    let asked = this.update_in(cx, |_, window, cx| {
        let asked = format!("{breaks} link{plural} will break");
        let detail = Some("Links into the other notebook are left as they are.");
        window.prompt(
            PromptLevel::Warning,
            &asked,
            detail,
            &[anyway, "Cancel"],
            cx,
        )
    });
    match asked {
        Ok(answer) => answer.await == Ok(0),
        Err(_) => false,
    }
}

fn name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn clash_answers(can_replace: bool) -> (&'static [(&'static str, Choice)], Option<&'static str>) {
    match can_replace {
        true => (
            &[
                ("Keep both", Choice::KeepBoth),
                ("Replace", Choice::Replace),
                ("Rename", Choice::Rename),
            ],
            Some("Replace puts the one there in the trash."),
        ),
        false => (
            &[("Keep both", Choice::KeepBoth), ("Rename", Choice::Rename)],
            None,
        ),
    }
}

async fn ask(
    name: &str,
    can_replace: bool,
    this: &WeakEntity<NotebookTree>,
    cx: &mut AsyncWindowContext,
) -> Option<Choice> {
    let (answers, detail) = clash_answers(can_replace);
    let labels: Vec<&str> = answers.iter().map(|(l, _)| *l).chain(["Cancel"]).collect();
    let answer = this
        .update_in(cx, |_, window, cx| {
            let asked = format!("{name} is there already");
            window.prompt(PromptLevel::Warning, &asked, detail, &labels, cx)
        })
        .ok()?;
    answers.get(answer.await.ok()?).map(|(_, c)| *c)
}
