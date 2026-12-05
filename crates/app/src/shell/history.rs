//! Back and forward through the screens a window showed, as in a browser.
use super::doc::load_note;
use super::registry::focus_open_note;
use super::{Arrival, Shell};
use gpui::{Context, Window};
use gpui_base::History;
use notebook::{LinkTarget, parse_link};
use runtime::{CanonicalPath, SaveError};
use std::path::PathBuf;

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
    Step(Step, Screen),
}

impl Shell {
    fn here(&self, cx: &Context<Self>) -> Visit {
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

    /// Go back or forward a note; a missing file leaves history, an unreadable one stays.
    pub fn step(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(to) = self.history.next(step).cloned() {
            self.navigate(NavKind::Step(step, to), window, cx);
        }
    }

    fn navigate(&mut self, kind: NavKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.store.read(cx).is_leased(&self.path) {
            return;
        }
        let (self_id, here, from_path) = (cx.entity_id(), self.here(cx), self.path.clone());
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
            let (path, arrival, step_dir) = match kind {
                NavKind::Follow(target) => {
                    let Some((raw, id)) = this
                        .update(cx, |s, cx| s.resolve_target(&target, cx))
                        .ok()
                        .flatten()
                    else {
                        return;
                    };
                    let raw_c = raw.clone();
                    match cx
                        .update(|_, cx| {
                            runtime::spawn_io(cx, move || CanonicalPath::resolve(&raw_c))
                        })
                        .unwrap()
                        .await
                    {
                        Ok(p) => (p, Arrival::Id(id), None),
                        Err(e) => {
                            let _ = this
                                .update(cx, |s, cx| s.fail(format!("{}: {e}", raw.display()), cx));
                            return;
                        }
                    }
                }
                NavKind::Step(step, Screen::Note(to)) => {
                    (to.path, Arrival::Caret(to.caret), Some(step))
                }
            };
            if cx
                .update(|_, cx| focus_open_note(&path, Some(self_id), arrival.clone(), cx))
                .unwrap_or(false)
            {
                return;
            }
            let read = cx
                .update(|_, cx| load_note(path.clone(), true, cx))
                .unwrap()
                .await;
            let _ = this.update_in(cx, |s, window, cx| {
                if !s.still_at(&from_path, flushed_rev, cx) {
                    return;
                }
                match read {
                    Ok(loaded) => {
                        if s.commit_open(loaded, arrival, window, cx).is_ok() {
                            match step_dir {
                                Some(step) => s.history.stepped(step, Screen::Note(here)),
                                None if s.here(cx) != here => {
                                    let to = Screen::Note(s.here(cx));
                                    s.history.followed(Screen::Note(here), to)
                                }
                                None => {}
                            }
                        }
                    }
                    Err(e) => {
                        s.fail(format!("{path}: {e}"), cx);
                        if let Some(step) = step_dir
                            && e.kind() == std::io::ErrorKind::NotFound
                        {
                            s.history.forget(step);
                        }
                    }
                }
                if step_dir.is_some() {
                    s.settle_focus(window, cx);
                }
            });
        }));
    }
}
