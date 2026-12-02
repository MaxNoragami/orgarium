//! Back and forward through the notes followed links led to, as in a browser.
use super::registry::focus_open_note;
use super::{Arrival, Shell};
use gpui::{Context, Window};
use notebook::{LinkTarget, parse_link};
use runtime::{CanonicalPath, LeaveError};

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

    /// Resolve `target` against the current index snapshot; external URLs open immediately.
    fn resolve_target(
        &mut self,
        target: &str,
        cx: &mut Context<Self>,
    ) -> Option<(std::path::PathBuf, Option<String>)> {
        let snap = self.notebook.read(cx).snapshot(cx);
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
        if self.store.read(cx).is_leased(&self.path) {
            return;
        }
        let self_id = cx.entity_id();
        let here = self.here(cx);
        let from_path = self.path.clone();
        let store = self.store.clone();
        let leave = store.update(cx, |s, cx| s.prepare_leave(&from_path, cx));
        let target = target.to_owned();
        self.pending_nav = Some(cx.spawn_in(window, async move |this, cx| {
            let flushed_rev = match leave.await {
                Ok(rev) => rev,
                Err(LeaveError::Leased) => return,
                Err(LeaveError::Save(e)) => {
                    let _ = this.update(cx, |s, cx| {
                        s.fail(format!("{}: {e}", from_path.file_stem()), cx);
                    });
                    return;
                }
            };
            let dest = this
                .update(cx, |s, cx| s.resolve_target(&target, cx))
                .ok()
                .flatten();
            let Some((raw_path, id)) = dest else { return };
            let raw = raw_path.clone();
            let resolved = cx
                .update(|_, cx| runtime::spawn_io(cx, move || CanonicalPath::resolve(&raw)))
                .unwrap()
                .await;
            let path = match resolved {
                Ok(p) => p,
                Err(e) => {
                    let _ = this.update(cx, |s, cx| {
                        s.fail(format!("{}: {e}", raw_path.display()), cx);
                    });
                    return;
                }
            };
            if cx
                .update(|_, cx| focus_open_note(&path, Some(self_id), Arrival::Id(id.clone()), cx))
                .unwrap_or(false)
            {
                return;
            }
            let p = path.clone();
            let read = cx
                .update(|_, cx| {
                    runtime::spawn_io(cx, move || {
                        let (body, hash) = runtime::read_existing(&p)?;
                        let root = notebook::root_for(p.as_path());
                        Ok::<_, std::io::Error>((body, hash, root))
                    })
                })
                .unwrap()
                .await;
            let (body, hash, root) = match read {
                Ok(ok) => ok,
                Err(e) => {
                    let _ = this.update(cx, |s, cx| s.fail(format!("{path}: {e}"), cx));
                    return;
                }
            };
            let _ = this.update_in(cx, |s, window, cx| {
                if !s.still_at(&from_path, flushed_rev, cx) {
                    return;
                }
                if s.commit_open(path, root, body, hash, Arrival::Id(id), window, cx)
                    .is_ok()
                    && s.here(cx) != here
                {
                    s.history.followed(here);
                }
            });
        }));
    }

    /// Go back or forward a note; a note whose file is not there leaves the history, and one that could not be read stays.
    pub fn step(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        let Some(to) = self.history.next(step).cloned() else {
            return;
        };
        if self.store.read(cx).is_leased(&self.path) {
            return;
        }
        let self_id = cx.entity_id();
        let here = self.here(cx);
        let from_path = self.path.clone();
        let store = self.store.clone();
        let leave = store.update(cx, |s, cx| s.prepare_leave(&from_path, cx));
        self.pending_nav = Some(cx.spawn_in(window, async move |this, cx| {
            let flushed_rev = match leave.await {
                Ok(rev) => rev,
                Err(LeaveError::Leased) => return,
                Err(LeaveError::Save(e)) => {
                    let _ = this.update(cx, |s, cx| {
                        s.fail(format!("{}: {e}", from_path.file_stem()), cx);
                    });
                    return;
                }
            };
            if cx
                .update(|_, cx| {
                    focus_open_note(&to.path, Some(self_id), Arrival::Caret(to.caret), cx)
                })
                .unwrap_or(false)
            {
                return;
            }
            let p = to.path.clone();
            let read = cx
                .update(|_, cx| {
                    runtime::spawn_io(cx, move || {
                        let (body, hash) = runtime::read_existing(&p)?;
                        let root = notebook::root_for(p.as_path());
                        Ok::<_, std::io::Error>((body, hash, root))
                    })
                })
                .unwrap()
                .await;
            let _ = this.update_in(cx, |s, window, cx| {
                if !s.still_at(&from_path, flushed_rev, cx) {
                    return;
                }
                match read {
                    Ok((body, hash, root)) => {
                        if s.commit_open(
                            to.path,
                            root,
                            body,
                            hash,
                            Arrival::Caret(to.caret),
                            window,
                            cx,
                        )
                        .is_ok()
                        {
                            s.history.stepped(step, here);
                        }
                    }
                    Err(e) => {
                        s.fail(format!("{}: {e}", to.path), cx);
                        if e.kind() == std::io::ErrorKind::NotFound {
                            s.history.forget(step);
                        }
                    }
                }
                s.settle_focus(window, cx);
            });
        }));
    }
}
