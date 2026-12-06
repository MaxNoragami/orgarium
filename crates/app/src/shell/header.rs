//! The header's buttons and how the keyboard reaches them: F6 moves between the page and the header, and Tab and the arrows move between its buttons.
use super::chrome;
use super::dashboard::Dashboard;
use super::frame::{Frame, Shown};
use super::history::Step;
use super::notebook_page::NotebookPage;
use gpui::{
    App, Context, FocusHandle, Focusable, FontWeight, InteractiveElement, IntoElement, KeyBinding,
    ParentElement, SharedString, Styled, Window, actions, div, px,
};
use note_page::style;

actions!(app, [SwitchFocus, FocusPage, NextControl, PrevControl]);

/// Key context of the header.
pub const HEADER: &str = "Header";

/// The header's buttons, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Back,
    Forward,
    Home,
    Sidebar,
    Minimize,
    Maximize,
    Close,
}

impl Control {
    pub const ALL: [Control; 7] = [
        Control::Back,
        Control::Forward,
        Control::Home,
        Control::Sidebar,
        Control::Minimize,
        Control::Maximize,
        Control::Close,
    ];

    /// The button's name, for tests and checks.
    pub fn id(self) -> &'static str {
        match self {
            Control::Sidebar => "sidebar",
            Control::Back => "back",
            Control::Forward => "forward",
            Control::Home => "home",
            Control::Minimize => "minimize",
            Control::Maximize => "maximize",
            Control::Close => "close",
        }
    }
}

/// The platform's key for the dashboard: as Finder's Home on macOS, and as a browser's home page elsewhere.
pub fn home_key(mac: bool) -> &'static str {
    if mac { "cmd-shift-h" } else { "alt-home" }
}

/// The Home button's tooltip, with its key.
pub fn home_about() -> SharedString {
    let key = if cfg!(target_os = "macos") {
        "Cmd+Shift+H"
    } else {
        "Alt+Home"
    };
    format!("The dashboard ({key})").into()
}

/// The key that shows or hides the sidebar: Ctrl+B is bold in the note.
pub fn sidebar_key(mac: bool) -> &'static str {
    if mac { "cmd-\\" } else { "ctrl-\\" }
}

/// The keys of Back and Forward on macOS or on Linux; the page uses Alt with the arrows for words on macOS.
pub fn step_keys(mac: bool) -> [&'static str; 2] {
    if mac {
        ["cmd-[", "cmd-]"]
    } else {
        ["alt-left", "alt-right"]
    }
}

/// The keys of the back and forward steps, as the tooltips name them.
pub fn shortcut(step: Step) -> &'static str {
    match (step, cfg!(target_os = "macos")) {
        (Step::Back, true) => "Cmd+[",
        (Step::Forward, true) => "Cmd+]",
        (Step::Back, false) => "Alt+Left",
        (Step::Forward, false) => "Alt+Right",
    }
}

/// What a button's tooltip says: the action and its key.
pub fn about(step: Step) -> SharedString {
    let name = match step {
        Step::Back => "Back",
        Step::Forward => "Forward",
    };
    format!("{name} ({})", shortcut(step)).into()
}

pub fn bind_keys(cx: &mut App) {
    let ctx = Some(HEADER);
    cx.bind_keys([
        KeyBinding::new("f6", SwitchFocus, None),
        KeyBinding::new("escape", FocusPage, ctx),
        KeyBinding::new("tab", NextControl, ctx),
        KeyBinding::new("right", NextControl, ctx),
        KeyBinding::new("shift-tab", PrevControl, ctx),
        KeyBinding::new("left", PrevControl, ctx),
    ]);
}

impl Frame {
    /// Whether `control` can be pressed now.
    pub fn enabled(&self, control: Control) -> bool {
        match control {
            Control::Back => self.history.can(Step::Back),
            Control::Forward => self.history.can(Step::Forward),
            Control::Home => !matches!(self.shown, Shown::Dashboard(_)),
            Control::Sidebar => matches!(self.shown, Shown::Note(_)) && self.sidebar.is_some(),
            _ => true,
        }
    }

    /// The focus handle of `control`.
    pub fn focus_of(&self, control: Control) -> &FocusHandle {
        let i = Control::ALL.iter().position(|c| *c == control).unwrap_or(0);
        &self.controls[i]
    }

    /// The header button with the keyboard focus.
    fn focused(&self, window: &Window) -> Option<Control> {
        Control::ALL
            .into_iter()
            .find(|c| self.focus_of(*c).is_focused(window))
    }

    /// F6: from the page to the sidebar while it shows, to the header's first button that works, and back to the
    /// page; nothing while the page has a menu, the picker, or the link field open, which keep the keys.
    pub fn switch_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Shown::Note(shell) = &self.shown
            && shell.read(cx).is_leased(cx)
        {
            return;
        }
        if self.focused(window).is_some() {
            return self.focus_page(window, cx);
        }
        if self.shows_sidebar(window) && !self.sidebar_has_keys(window, cx) {
            return self.focus_sidebar(window, cx);
        }
        self.move_focus(0, 1, window, cx);
    }

    /// After the history changed: a focused button that went disabled hands the focus to the next one that works.
    pub fn settle_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.focused(window).is_some_and(|c| !self.enabled(c)) {
            self.next_control(1, window, cx);
        }
    }

    /// Give the keys to what the window shows: the note's page, or the dashboard's list.
    pub fn focus_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.shown {
            Shown::Note(shell) => window.focus(&shell.read(cx).page.focus_handle(cx), cx),
            Shown::Dashboard(d) => Dashboard::focus(d, window, cx),
            Shown::Notebook(p) => NotebookPage::focus(p, window, cx),
        }
        cx.notify();
    }

    /// Move the focus `by` one button either way, skipping disabled ones and wrapping around.
    pub fn next_control(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.focused(window).map_or(0, |c| {
            let i = Control::ALL.iter().position(|x| *x == c).unwrap_or(0);
            i as isize + by
        });
        self.move_focus(at, by, window, cx);
    }

    /// Focus the first enabled button from index `at`, looking `by` one way.
    fn move_focus(&mut self, at: isize, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let n = Control::ALL.len() as isize;
        let found = (0..n)
            .map(|k| Control::ALL[(at + by * k).rem_euclid(n) as usize])
            .find(|c| self.enabled(*c));
        if let Some(c) = found {
            window.focus(&self.focus_of(c).clone(), cx);
            cx.notify();
        }
    }
}

/// How the header draws: Back, Forward, and Home, the note's name and the last failure, and the window's buttons.
impl Frame {
    /// The icon button for `control`, named `name`, focusable from the keyboard.
    fn control(&self, control: Control, icon: ui_kit::Icon, name: &'static str) -> ui_kit::Button {
        let pal = ui_kit::Palette {
            ink: style::muted(),
            ..style::palette()
        };
        ui_kit::Button::new(control.id(), "", pal)
            .icon(icon)
            .label(name)
            .disabled(!self.enabled(control))
            .track_focus(self.focus_of(control))
            .min_w(px(36.))
            .h(px(28.))
    }

    /// Back, Forward, and Home, each with its key in the tooltip.
    fn steps(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let step = |f: &Self, s: Step, control, icon, name| {
            f.control(control, icon, name)
                .about(about(s))
                .on_click(cx.listener(move |f, _, window, cx| f.step(s, window, cx)))
        };
        let back = step(
            self,
            Step::Back,
            Control::Back,
            ui_kit::Icon::ChevronLeft,
            "Back",
        );
        let forward = step(
            self,
            Step::Forward,
            Control::Forward,
            ui_kit::Icon::ChevronRight,
            "Forward",
        );
        let home = self
            .control(Control::Home, ui_kit::Icon::House, "Home")
            .about(home_about())
            .on_click(cx.listener(|f, _, window, cx| f.go_home(window, cx)));
        let sidebar = self.enabled(Control::Sidebar).then(|| {
            let key = if cfg!(target_os = "macos") {
                "Cmd+\\"
            } else {
                "Ctrl+\\"
            };
            self.control(Control::Sidebar, ui_kit::Icon::PanelLeft, "Sidebar")
                .about(format!("Sidebar ({key})"))
                .on(self.side_open)
                .on_click(cx.listener(|f, _, window, cx| f.toggle_sidebar(window, cx)))
        });
        div()
            .flex()
            .gap_1()
            .child(back)
            .child(forward)
            .child(home)
            .children(sidebar)
    }

    /// The note's file name and the last thing that went wrong, on the part of the header that drags the window.
    fn title(&self, cx: &App) -> impl IntoElement {
        let (name, error) = match &self.shown {
            Shown::Note(shell) => {
                let s = shell.read(cx);
                (Some(s.name()), s.error.clone())
            }
            _ => (None, self.error.clone()),
        };
        chrome::drag_area()
            .flex()
            .gap_2()
            .items_center()
            .text_color(style::muted())
            .children(name)
            .children(error.map(|e| {
                div()
                    .id("error")
                    .text_color(gpui::rgb(0xb3261e))
                    .font_weight(FontWeight::MEDIUM)
                    .child(e)
            }))
    }

    pub(super) fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let conflict = match &self.shown {
            Shown::Note(shell) if shell.read(cx).is_conflict(cx) => {
                Some(chrome::conflict(shell, cx))
            }
            _ => None,
        };
        div()
            .id("header")
            .key_context(HEADER)
            .on_action(cx.listener(|f, _: &NextControl, w, cx| f.next_control(1, w, cx)))
            .on_action(cx.listener(|f, _: &PrevControl, w, cx| f.next_control(-1, w, cx)))
            .on_action(cx.listener(|f, _: &FocusPage, w, cx| f.focus_page(w, cx)))
            .h(chrome::HEADER_HEIGHT)
            .w_full()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .font_family(style::SANS)
            .text_size(px(13.))
            .child(self.steps(cx))
            .child(self.title(cx))
            .children(conflict)
            .child(self.window_controls(cx))
    }

    fn window_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .gap_1()
            .child(
                self.control(Control::Minimize, ui_kit::Icon::Minus, "Minimize")
                    .on_click(|_, window, _| window.minimize_window()),
            )
            .child(
                self.control(Control::Maximize, ui_kit::Icon::Square, "Maximize")
                    .on_click(|_, window, _| window.zoom_window()),
            )
            .child(
                self.control(Control::Close, ui_kit::Icon::X, "Close")
                    .on_click(cx.listener(|f, _, window, cx| {
                        if f.request_close(window, cx) {
                            window.remove_window();
                        }
                    })),
            )
    }
}
