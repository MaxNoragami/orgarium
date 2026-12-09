//! Back and forward through the screens a window showed, as in a browser.
use super::doc::{LoadedNote, load_note};
use super::registry::focus_open_note;
use super::tabs::Key;
use super::{Arrival, Shell};
use gpui::{App, AsyncWindowContext, Context, EventEmitter, WeakEntity, Window};
use gpui_base::History;
use notebook::{LinkTarget, parse_link};
use runtime::{CanonicalPath, SaveError};
use std::path::{Path, PathBuf};

/// A note left, and the caret to put back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Visit {
    pub path: CanonicalPath,
    pub caret: usize,
}

/// Which way to move through the history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Back,
    Forward,
}

/// What a window shows, and what to put back on returning to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Screen {
    Note(Visit),
    Dashboard,
    Notebook(Listing),
}

/// A tab's page as it was left: the tab, the filter typed, the tree or the list, and the row selected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listing {
    pub tab: Key,
    pub filter: String,
    pub tree: bool,
    pub selected: Option<gpui::SharedString>,
}

impl Listing {
    pub fn of(tab: Key) -> Listing {
        Listing {
            tab,
            filter: String::new(),
            tree: true,
            selected: None,
        }
    }
}

/// A move a note's view made on its own, which the window's trail records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Moved {
    /// A link opened `to` in place of `from`.
    Followed { from: Visit, to: Visit },
    /// Back or Forward ended: it left `from` if it moved, and found the note gone if `gone`.
    Stepped {
        step: Step,
        from: Option<Visit>,
        gone: bool,
    },
}

/// What a window has shown, on GPUI Kit's browser-style history, whose last entry is what it shows now.
pub struct Trail(History<Screen>);

impl Trail {
    pub fn new(here: Screen) -> Self {
        let mut history = History::new();
        history.push(here);
        Trail(history)
    }

    pub fn can(&self, step: Step) -> bool {
        match step {
            Step::Back => self.0.can_back(),
            Step::Forward => self.0.can_forward(),
        }
    }

    /// The screen one step away, without going there.
    pub fn next(&self, step: Step) -> Option<&Screen> {
        match step {
            Step::Back => self.0.entries().rev().nth(1),
            Step::Forward => self.0.forward_entries().next(),
        }
    }

    /// Replace the current screen in place (e.g. after trashing the open note).
    pub fn replace_current(&mut self, screen: Screen) {
        self.0.replace_current(screen);
    }

    /// Left `from`, as it was then, for `to`: what was ahead is dropped.
    pub fn followed(&mut self, from: Screen, to: Screen) {
        self.0.replace_current(from);
        self.0.push(to);
    }

    /// Left `from`, as it was then, one step either way.
    pub fn stepped(&mut self, step: Step, from: Screen) {
        self.0.replace_current(from);
        match step {
            Step::Back => _ = self.0.back(),
            Step::Forward => _ = self.0.forward(),
        }
    }

    /// Drop the screen one step away, which is gone.
    pub fn forget(&mut self, step: Step) {
        let (behind, ahead) = (self.0.entries().len(), self.0.forward_entries().len());
        // `retain` sees the screens from the first to the current, then those ahead from the furthest to the nearest.
        let gone = match step {
            Step::Back if behind > 1 => behind - 2,
            Step::Forward if ahead > 0 => behind + ahead - 1,
            _ => return,
        };
        let mut n = 0;
        self.0.retain(|_| {
            n += 1;
            n - 1 != gone
        });
    }

    /// Rewrite any note/notebook paths in the history when `from` moves to `to`.
    pub fn moved(&mut self, from: &Path, to: &Path) {
        let remap_screen = |s: &Screen| match s {
            Screen::Note(v) => match notebook::remap_path(v.path.as_path(), from, to) {
                Some(next) => Screen::Note(Visit {
                    path: CanonicalPath::from_resolved(next),
                    caret: v.caret,
                }),
                None => s.clone(),
            },
            Screen::Notebook(l) => {
                match l.tab.root().and_then(|r| notebook::remap_path(r, from, to)) {
                    Some(next) => Screen::Notebook(Listing {
                        tab: Key::Notebook(next),
                        ..l.clone()
                    }),
                    None => s.clone(),
                }
            }
            Screen::Dashboard => Screen::Dashboard,
        };
        let back: Vec<Screen> = self.0.entries().map(remap_screen).collect();
        let fwd: Vec<Screen> = self.0.forward_entries().map(remap_screen).collect();
        let mut next = History::new();
        for s in back {
            next.push(s);
        }
        for s in &fwd {
            next.push(s.clone());
        }
        for _ in 0..fwd.len() {
            let _ = next.back();
        }
        self.0 = next;
    }

    /// Drop every note entry at or under `path` (e.g. after moving it to the trash).
    pub fn forget_under(&mut self, path: &Path) {
        self.0
            .retain(|s| !matches!(s, Screen::Note(v) if v.path.as_path().starts_with(path)));
    }

    /// The screens behind and ahead, the nearest last in each.
    #[cfg(test)]
    pub fn stacks(&self) -> (Vec<&Screen>, Vec<&Screen>) {
        let behind = self.0.entries().len().saturating_sub(1);
        let back = self.0.entries().take(behind).collect();
        (back, self.0.forward_entries().rev().collect())
    }
}

enum NavKind {
    Follow(String),
    Open(PathBuf),
    Step(Step, Visit),
}

impl EventEmitter<Moved> for Shell {}

/// A failure the note's view reports, such as a link with no note or a note that could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failed(pub String);

impl EventEmitter<Failed> for Shell {}

impl Shell {
    pub(super) fn here(&self, cx: &App) -> Visit {
        Visit {
            path: self.path.clone(),
            caret: self.page.read(cx).editor.sel.head,
        }
    }

    fn resolve_target(
        &mut self,
        target: &str,
        cx: &mut Context<Self>,
    ) -> Option<(PathBuf, Option<String>)> {
        let snap = self.notebook.read(cx).snapshot();
        match parse_link(target, self.path.as_path()) {
            Some(LinkTarget::Id(id)) => match snap.lookup_id(&id) {
                Some(path) => Some((path.to_path_buf(), Some(id))),
                None if !snap.is_ready() => {
                    self.fail("Still indexing notebook...".into(), cx);
                    None
                }
                None => {
                    self.fail(format!("No note for {target}"), cx);
                    None
                }
            },
            Some(LinkTarget::File(path)) => Some((path, None)),
            Some(LinkTarget::External(url)) => {
                cx.open_url(&url);
                None
            }
            None => {
                self.fail(format!("No note for {target}"), cx);
                None
            }
        }
    }

    /// Follow a link: notes open here asynchronously (or focus the window that already owns them).
    pub fn follow(&mut self, target: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.navigate(NavKind::Follow(target.to_owned()), window, cx);
    }

    /// Open the note at `path` here, as a link to it would.
    pub fn open(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.navigate(NavKind::Open(path), window, cx);
    }

    /// Go back or forward to the note `to`, for the window, which hears how it went as [`Moved::Stepped`].
    pub fn step_to(&mut self, step: Step, to: Visit, window: &mut Window, cx: &mut Context<Self>) {
        self.navigate(NavKind::Step(step, to), window, cx);
    }

    fn navigate(&mut self, kind: NavKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_leased(cx) {
            return;
        }
        let (here, from_path) = (self.here(cx), self.path.clone());
        let leave = self
            .store
            .update(cx, |s, cx| s.flush_one(&from_path, false, true, cx));
        self.pending_nav = Some(cx.spawn_in(window, async move |this, cx| {
            let flushed_rev = match leave.await {
                Ok(rev) => rev,
                Err(SaveError::Leased) => return,
                Err(e) => {
                    let _ = this.update(cx, |s, cx| {
                        s.fail(format!("{}: {e}", from_path.file_stem()), cx)
                    });
                    return;
                }
            };
            let Some(to) = resolve_nav(&this, kind, cx).await else {
                return;
            };
            let read = cx
                .update(|_, cx| load_note(to.path.clone(), true, cx))
                .unwrap()
                .await;
            let from = Leaving {
                path: from_path,
                rev: flushed_rev,
                here,
            };
            let _ = this.update_in(cx, |s, window, cx| s.finish_nav(from, to, read, window, cx));
        }));
    }

    /// Focus the window that shows `to` by now, or else open it here unless this window can no longer leave `from`.
    fn finish_nav(
        &mut self,
        from: Leaving,
        to: Going,
        read: std::io::Result<LoadedNote>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.still_at(&from.path, from.rev, cx) {
            return;
        }
        if focus_open_note(&to.path, Some(cx.entity_id()), to.arrival.clone(), cx) {
            return;
        }
        let (mut moved, mut gone) = (false, false);
        match read {
            // `still_at` and the focus above leave only a missing ID to fail on, which `commit_open` reports.
            Ok(loaded) => moved = self.commit_open(loaded, to.arrival, window, cx).is_ok(),
            Err(e) => {
                self.fail(super::shown::open_error(to.path.as_path(), &e), cx);
                gone = e.kind() == std::io::ErrorKind::NotFound;
            }
        }
        let here = from.here;
        let left = moved.then_some(here.clone());
        match to.step {
            Some(step) => cx.emit(Moved::Stepped {
                step,
                from: left,
                gone,
            }),
            None if moved && self.here(cx) != here => {
                let to = self.here(cx);
                cx.emit(Moved::Followed { from: here, to });
            }
            None => {}
        }
    }
}

/// Where a navigation leaves: the note, the page revision flushed before leaving, and the visit to return to.
struct Leaving {
    path: CanonicalPath,
    rev: u64,
    here: Visit,
}

/// Where a navigation goes: the note, where its caret lands, and the history step it takes, if any.
struct Going {
    path: CanonicalPath,
    arrival: Arrival,
    step: Option<Step>,
}

async fn resolve_nav(
    this: &WeakEntity<Shell>,
    kind: NavKind,
    cx: &mut AsyncWindowContext,
) -> Option<Going> {
    match kind {
        NavKind::Step(step, to) => Some(Going {
            path: to.path,
            arrival: Arrival::Caret(to.caret),
            step: Some(step),
        }),
        NavKind::Follow(target) => {
            if let Ok(wait) = this.update(cx, |s, cx| {
                s.notebook.update(cx, |nb, cx| nb.when_refreshed(cx))
            }) {
                wait.await;
            }
            let (raw, id) = this
                .update(cx, |s, cx| s.resolve_target(&target, cx))
                .ok()??;
            resolve_canon(this, raw, id, cx).await
        }
        NavKind::Open(raw) => resolve_canon(this, raw, None, cx).await,
    }
}

async fn resolve_canon(
    this: &WeakEntity<Shell>,
    raw: PathBuf,
    id: Option<String>,
    cx: &mut AsyncWindowContext,
) -> Option<Going> {
    let raw_c = raw.clone();
    match cx
        .update(|_, cx| runtime::spawn_io(cx, move || CanonicalPath::resolve(&raw_c)))
        .ok()?
        .await
    {
        Ok(path) => Some(Going {
            path,
            arrival: Arrival::Id(id),
            step: None,
        }),
        Err(e) => {
            let _ = this.update(cx, |s, cx| s.fail(super::shown::open_error(&raw, &e), cx));
            None
        }
    }
}
