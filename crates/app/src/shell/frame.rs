//! A window: its frame and header, Back and Forward through what it showed, and the screen it shows now.
use super::dashboard::{Dashboard, DashboardEvent};
use super::doc::{LoadedNote, load_note};
use super::header::{Control, SwitchFocus};
use super::history::{Moved, Screen, Step, Trail};
use super::registry::{caret_of, focus_existing};
use super::{GoBack, GoForward, GoHome, Quit, SaveNow, Shell, chrome};
use gpui::{
    App, AppContext, Bounds, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Render, Styled, Subscription, Task, TitlebarOptions, Window, WindowBounds,
    WindowDecorations, WindowOptions, div, px, size,
};
use runtime::CanonicalPath;
use std::io::ErrorKind;
use std::path::PathBuf;

/// What a window shows now.
pub(super) enum Shown {
    Note(Entity<Shell>),
    Dashboard(Entity<Dashboard>),
}

pub struct Frame {
    pub(super) shown: Shown,
    /// What the window showed before and after, with the caret to put back in each note.
    pub(super) history: Trail,
    /// Focus of each header button, in `Control::ALL` order.
    pub(super) controls: Vec<FocusHandle>,
    /// Why the last note asked for from the dashboard did not open.
    pub(super) error: Option<String>,
    pending: Option<Task<()>>,
    _shown_events: Subscription,
}

impl Frame {
    /// A window showing `loaded`, at `caret` or else where it was left.
    pub fn note(
        loaded: LoadedNote,
        caret: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let shell = new_shell(loaded, caret, window, cx);
        let here = Screen::Note(shell.read(cx).here(cx));
        Self::showing(Shown::Note(shell), here, window, cx)
    }

    /// A window showing the dashboard.
    pub fn dashboard(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let dashboard = cx.new(|cx| Dashboard::new(window, cx));
        Self::showing(Shown::Dashboard(dashboard), Screen::Dashboard, window, cx)
    }

    fn showing(shown: Shown, here: Screen, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let frame = Frame {
            _shown_events: Self::listen(&shown, window, cx),
            shown,
            history: Trail::new(here),
            controls: Control::ALL.iter().map(|_| cx.focus_handle()).collect(),
            error: None,
            pending: None,
        };
        if let Shown::Dashboard(d) = &frame.shown {
            Dashboard::focus(d, window, cx);
        }
        frame
    }

    fn listen(shown: &Shown, window: &mut Window, cx: &mut Context<Self>) -> Subscription {
        match shown {
            Shown::Note(shell) => cx.subscribe_in(shell, window, Self::on_moved),
            Shown::Dashboard(d) => cx.subscribe_in(d, window, Self::on_dashboard),
        }
    }

    /// The note the window shows, if it shows one.
    pub fn shell(&self) -> Option<&Entity<Shell>> {
        match &self.shown {
            Shown::Note(shell) => Some(shell),
            Shown::Dashboard(_) => None,
        }
    }

    fn show(&mut self, shown: Shown, window: &mut Window, cx: &mut Context<Self>) {
        self._shown_events = Self::listen(&shown, window, cx);
        (self.shown, self.error) = (shown, None);
        self.focus_page(window, cx);
    }

    fn on_moved(
        &mut self,
        _: &Entity<Shell>,
        moved: &Moved,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match moved.clone() {
            Moved::Followed { from, to } => {
                self.history.followed(Screen::Note(from), Screen::Note(to))
            }
            Moved::Stepped { step, from, gone } => {
                match from {
                    Some(from) => self.history.stepped(step, Screen::Note(from)),
                    None if gone => self.history.forget(step),
                    None => {}
                }
                self.settle_focus(window, cx);
            }
        }
        cx.notify();
    }

    fn on_dashboard(
        &mut self,
        _: &Entity<Dashboard>,
        event: &DashboardEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let DashboardEvent::Open(paths) = event;
        let Some((first, rest)) = paths.split_first() else {
            return;
        };
        self.open_here(first.clone(), None, window, cx);
        for path in rest {
            let path = path.clone();
            let resolve = runtime::spawn_io(cx, move || CanonicalPath::resolve(&path));
            cx.spawn(async move |_, cx| {
                if let Ok(path) = resolve.await {
                    cx.update(|cx| crate::open_or_focus(path, cx));
                }
            })
            .detach();
        }
    }

    /// Back or Forward, to whatever the window showed there.
    pub fn step(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        let Some(to) = self.history.next(step).cloned() else {
            return;
        };
        match (&self.shown, to) {
            (Shown::Note(shell), Screen::Note(v)) => {
                shell.update(cx, |s, cx| s.step_to(step, v, window, cx))
            }
            (Shown::Note(_), Screen::Dashboard) => self.leave_for_dashboard(Some(step), window, cx),
            (Shown::Dashboard(_), Screen::Note(v)) => self.open_here(
                v.path.as_path().to_path_buf(),
                Some((step, v.caret)),
                window,
                cx,
            ),
            (Shown::Dashboard(_), Screen::Dashboard) => {
                self.history.stepped(step, Screen::Dashboard);
                cx.notify();
            }
        }
    }

    /// Home: save the note and show the dashboard, with the note one step back.
    pub fn go_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_for_dashboard(None, window, cx);
    }

    /// Save the note and let it go, then show the dashboard: one `step` either way, or else as a new screen.
    fn leave_for_dashboard(
        &mut self,
        step: Option<Step>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Shown::Note(shell) = &self.shown else {
            return;
        };
        let leave = shell.update(cx, |s, cx| s.leave(window, cx));
        self.pending = Some(cx.spawn_in(window, async move |this, cx| {
            let Some(here) = leave.await else {
                return;
            };
            let _ = this.update_in(cx, |f, window, cx| {
                let dashboard = cx.new(|cx| Dashboard::new(window, cx));
                f.show(Shown::Dashboard(dashboard), window, cx);
                match step {
                    Some(step) => f.history.stepped(step, Screen::Note(here)),
                    None => f.history.followed(Screen::Note(here), Screen::Dashboard),
                }
                f.settle_focus(window, cx);
            });
        }));
    }

    /// Open the note at `path` in place of the dashboard, or bring forward the window that has it. A `step` back or
    /// forward puts its caret back, and drops it from the trail if it is gone.
    fn open_here(
        &mut self,
        path: PathBuf,
        step: Option<(Step, usize)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let read = runtime::spawn_io(cx, move || CanonicalPath::resolve(&path));
        self.pending = Some(cx.spawn_in(window, async move |this, cx| {
            let read = match read.await {
                Ok(path) => {
                    let Ok(load) = cx.update(|_, cx| {
                        (!focus_existing(&path, cx)).then(|| load_note(path.clone(), true, cx))
                    }) else {
                        return;
                    };
                    let Some(load) = load else {
                        return;
                    };
                    load.await.map_err(|e| (format!("{path}: {e}"), e.kind()))
                }
                Err(e) => Err((e.to_string(), e.kind())),
            };
            let _ = this.update_in(cx, |f, window, cx| f.opened(read, step, window, cx));
        }));
    }

    fn opened(
        &mut self,
        read: Result<LoadedNote, (String, ErrorKind)>,
        step: Option<(Step, usize)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(self.shown, Shown::Dashboard(_)) {
            return;
        }
        match read {
            Ok(loaded) if !focus_existing(&loaded.path, cx) => {
                let caret = step.map(|(_, at)| at);
                let shell = new_shell(loaded, caret, window, cx);
                let here = Screen::Note(shell.read(cx).here(cx));
                self.show(Shown::Note(shell), window, cx);
                match step {
                    Some((step, _)) => self.history.stepped(step, Screen::Dashboard),
                    None => self.history.followed(Screen::Dashboard, here),
                }
            }
            Ok(_) => {}
            Err((e, kind)) => {
                self.error = Some(e);
                if let Some((step, _)) = step
                    && kind == ErrorKind::NotFound
                {
                    self.history.forget(step);
                }
            }
        }
        self.settle_focus(window, cx);
        cx.notify();
    }

    /// Close the window: a note's is saved first, asking if it does not save. True if it closes now.
    pub fn request_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match &self.shown {
            Shown::Note(shell) => shell.update(cx, |s, cx| s.request_close(window, cx)),
            Shown::Dashboard(_) => true,
        }
    }
}

impl Render for Frame {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match &self.shown {
            Shown::Note(shell) => shell.clone().into_any_element(),
            Shown::Dashboard(d) => d.clone().into_any_element(),
        };
        let page = chrome::framed(self.header(cx), body, window);
        let root = div()
            .key_context("App")
            .size_full()
            .on_action(cx.listener(|f, _: &SaveNow, _, cx| {
                if let Some(shell) = f.shell() {
                    shell.update(cx, |s, cx| s.save_now(cx));
                }
            }))
            .on_action(cx.listener(|f, _: &GoBack, w, cx| f.step(Step::Back, w, cx)))
            .on_action(cx.listener(|f, _: &GoForward, w, cx| f.step(Step::Forward, w, cx)))
            .on_action(cx.listener(|f, _: &GoHome, w, cx| f.go_home(w, cx)))
            .on_action(cx.listener(|f, _: &SwitchFocus, w, cx| f.switch_focus(w, cx)))
            .on_action(cx.listener(|_, _: &Quit, _, cx| cx.defer(super::registry::request_quit)))
            .child(page);
        chrome::mouse_steps(
            root,
            cx.listener(|f, _, w, cx| f.step(Step::Back, w, cx)),
            cx.listener(|f, _, w, cx| f.step(Step::Forward, w, cx)),
        )
    }
}

fn new_shell(
    loaded: LoadedNote,
    caret: Option<usize>,
    window: &mut Window,
    cx: &mut Context<Frame>,
) -> Entity<Shell> {
    let caret = caret.or_else(|| caret_of(&loaded.path, cx));
    cx.new(|cx| Shell::new(loaded.path, loaded.scope, loaded.base, caret, window, cx))
}

fn options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(980.), px(840.)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("Orgarium".into()),
            appears_transparent: true,
            ..Default::default()
        }),
        window_decorations: Some(WindowDecorations::Client),
        window_min_size: Some(size(px(360.), px(240.))),
        app_id: Some("orgarium".into()),
        ..Default::default()
    }
}

fn open_window(
    build: impl FnOnce(&mut Window, &mut Context<Frame>) -> Frame,
    cx: &mut App,
) -> Result<(), String> {
    cx.open_window(options(cx), |window, cx| {
        let frame = cx.new(|cx| build(window, cx));
        let weak = frame.downgrade();
        window.on_window_should_close(cx, move |w, cx| {
            weak.update(cx, |f, cx| f.request_close(w, cx))
                .unwrap_or(true)
        });
        frame
    })
    .map(|_| ())
    .map_err(|e| format!("could not open a window: {e}"))
}

/// Open a window showing `loaded`, at `caret` or else where it was left.
pub fn open_note_window(
    loaded: LoadedNote,
    caret: Option<usize>,
    cx: &mut App,
) -> Result<(), String> {
    open_window(|window, cx| Frame::note(loaded, caret, window, cx), cx)
}

/// Open a window showing the dashboard.
pub fn open_dashboard_window(cx: &mut App) -> Result<(), String> {
    open_window(Frame::dashboard, cx)
}

/// Bring forward a window that shows the dashboard, or open one.
pub fn show_dashboard(cx: &mut App) {
    let shows = cx.windows().into_iter().find(|w| {
        w.downcast::<Frame>()
            .and_then(|f| {
                f.read(cx)
                    .ok()
                    .map(|f| matches!(f.shown, Shown::Dashboard(_)))
            })
            .unwrap_or(false)
    });
    match shows {
        Some(w) => _ = w.update(cx, |_, window, _| window.activate_window()),
        None => {
            if let Err(e) = open_dashboard_window(cx) {
                crate::report(e);
            }
        }
    }
    cx.activate(true);
}
