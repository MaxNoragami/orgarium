//! Back and forward through the notes followed links led to, as in a browser.
use super::{Arrival, Miss, Shell};
use gpui::{Context, Window};
use notebook::Destination;
use std::path::PathBuf;

/// A note left, and the caret to put back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Visit {
    pub path: PathBuf,
    pub caret: usize,
}

/// Which way to move through the history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Back,
    Forward,
}

/// The notes behind and ahead of the open one, the nearest last.
#[derive(Default)]
pub struct History {
    pub back: Vec<Visit>,
    pub forward: Vec<Visit>,
}

impl History {
    /// Whether there is a note to go to `step`'s way.
    pub fn can(&self, step: Step) -> bool {
        !self.stack(step).is_empty()
    }

    /// The note a `step` goes to.
    pub fn next(&self, step: Step) -> Option<&Visit> {
        self.stack(step).last()
    }

    /// After a link led away from `from`: it is one back, and nothing is ahead.
    pub fn followed(&mut self, from: Visit) {
        self.back.push(from);
        self.forward.clear();
    }

    /// After a `step` left `from`: the note gone to leaves its stack, and `from` joins the other.
    pub fn stepped(&mut self, step: Step, from: Visit) {
        let (to, other) = match step {
            Step::Back => (&mut self.back, &mut self.forward),
            Step::Forward => (&mut self.forward, &mut self.back),
        };
        to.pop();
        other.push(from);
    }

    /// Drop the note a `step` goes to, when its file is gone.
    pub fn forget(&mut self, step: Step) {
        match step {
            Step::Back => self.back.pop(),
            Step::Forward => self.forward.pop(),
        };
    }

    fn stack(&self, step: Step) -> &Vec<Visit> {
        match step {
            Step::Back => &self.back,
            Step::Forward => &self.forward,
        }
    }
}

impl Shell {
    /// The open note and its caret.
    fn here(&self, cx: &Context<Self>) -> Visit {
        Visit {
            path: self.path.clone(),
            caret: self.page.read(cx).editor.sel.head,
        }
    }

    /// Whether the open note may be left: nothing on the page holds a draft or a choice, and the note is saved.
    fn may_leave(&mut self, cx: &mut Context<Self>) -> bool {
        !self.page.read(cx).has_overlay() && self.save(cx)
    }

    /// Follow a link: notes open here, everything else in the system.
    pub fn follow(&mut self, target: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_leave(cx) {
            return;
        }
        match self.index.resolve(target, &self.path) {
            Some(Destination::Note { path, id }) => {
                let here = self.here(cx);
                if self.go(path, Arrival::Id(id), window, cx).is_ok() && self.here(cx) != here {
                    self.history.followed(here);
                }
            }
            Some(Destination::External(url)) => cx.open_url(&url),
            None => self.fail(format!("No note for {target}"), cx),
        }
    }

    /// Go back or forward a note; a note whose file is not there leaves the history, and one that could not be read stays.
    pub fn step(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        let Some(to) = self.history.next(step).cloned() else {
            return;
        };
        if !self.may_leave(cx) {
            return;
        }
        let here = self.here(cx);
        match self.go(to.path.clone(), Arrival::Caret(to.caret), window, cx) {
            Ok(()) => self.history.stepped(step, here),
            Err(Miss::Gone) => self.history.forget(step),
            Err(_) => {}
        }
        self.settle_focus(window, cx);
    }
}
