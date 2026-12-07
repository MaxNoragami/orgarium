//! The header's buttons and how the keyboard reaches them: F6 moves between the page and the header, and Tab and the arrows move between its buttons.
use super::chrome;
use super::dashboard::Dashboard;
use super::frame::{Frame, Shown};
use super::history::Step;
use super::notebook_page::NotebookPage;
use gpui::{
    App, Context, FocusHandle, Focusable, FontWeight, InteractiveElement, IntoElement, KeyBinding,
    ParentElement, SharedString, Styled, Window, actions, div, prelude::FluentBuilder, px,
};
use note_page::style;

actions!(app, [SwitchFocus, FocusPage, NextControl, PrevControl]);

/// The width the sidebar button, Back, and Forward take together, and the sidebar button alone.
pub(super) const STEPS: f32 = 116.;
const SIDEBAR: f32 = 36.;

/// Key context of the header.
pub const HEADER: &str = "Header";

/// The header's buttons, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Drawer,
    Back,
    Forward,
    Minimize,
    Maximize,
    Close,
}

impl Control {
    pub const ALL: [Control; 6] = [
        Control::Drawer,
        Control::Back,
        Control::Forward,
        Control::Minimize,
        Control::Maximize,
        Control::Close,
    ];

    /// The button's name, for tests and checks.
    pub fn id(self) -> &'static str {
        match self {
            Control::Drawer => "sidebar",
            Control::Back => "back",
            Control::Forward => "forward",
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

/// Display text of the dashboard key, for tooltips.
pub fn home_shortcut(mac: bool) -> &'static str {
    if mac { "Cmd+Shift+H" } else { "Alt+Home" }
}

/// The key that opens or closes the drawer: Ctrl+B is bold in the note.
pub fn drawer_key(mac: bool) -> &'static str {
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
            Control::Drawer => self.sidebar_works,
            Control::Back => self.history.can(Step::Back),
            Control::Forward => self.history.can(Step::Forward),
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

    /// F6: from the page to the first button that works, and back to the page; nothing while the page has a menu,
    /// the picker, or the link field open, which keep the keys.
    pub fn switch_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Shown::Note(shell) = &self.shown
            && shell.read(cx).is_leased(cx)
        {
            return;
        }
        if self.focused(window).is_some() {
            return self.focus_page(window, cx);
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

/// How the header draws: Back and Forward, the note's name and the last failure, and the window's buttons.
impl Frame {
    /// The icon button for `control`, named `name`, focusable from the keyboard.
    pub(super) fn control(
        &self,
        control: Control,
        icon: ui_kit::Icon,
        name: &'static str,
    ) -> ui_kit::Button {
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

    /// The sidebar button, then Back and Forward, each with its key in the tooltip. The drawer's header has them at
    /// the same place as the page's, so they stay put as it comes and goes.
    pub(super) fn steps(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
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
        div()
            .flex_none()
            .w(px(STEPS))
            .flex()
            .gap_1()
            // The sidebar button's place: [`Frame::sidebar_button`] lies over it, the same in either header.
            .child(div().flex_none().w(px(SIDEBAR)))
            .child(back)
            .child(forward)
    }

    /// The sidebar button, drawn once over the window's header at the place the headers keep for it, so it stays
    /// one button as the drawer comes and goes over it. The pointer resting on it opens the drawer, as on the spine.
    pub(super) fn sidebar_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let key = if cfg!(target_os = "macos") {
            "Cmd+\\"
        } else {
            "Ctrl+\\"
        };
        let button = self
            .control(Control::Drawer, ui_kit::Icon::PanelLeft, "Sidebar")
            .about(format!("Pin or unpin the sidebar ({key})"))
            .on_click(cx.listener(|f, _, window, cx| f.toggle_drawer(window, cx)));
        // The pointer resting on it opens the drawer, as on the spine.
        let area = self.drawer.button.clone();
        let mark = gpui::canvas(move |b, _, _| area.set(Some(b)), |_, _, _, _| {});
        let weak = cx.weak_entity();
        let sidebar = ui_kit::hover_zone("sidebar-zone", move |over, window, cx| {
            _ = weak.update(cx, |f, cx| f.hover_area(true, over, window, cx));
        })
        .relative()
        .child(mark.absolute().size_full())
        .child(button);
        self.header_keys(div(), cx)
            .absolute()
            .left(px(super::spine::WIDTH + 12.))
            .top((chrome::HEADER_HEIGHT - px(28.)) / 2.)
            .child(sidebar)
    }

    /// The note's title (plus its file name when `show_file` is true and it differs) and the last error, on the header's drag area.
    pub(super) fn title(&self, named: bool, show_file: bool, cx: &App) -> impl IntoElement + use<> {
        let (title, file, error) = match &self.shown {
            Shown::Note(shell) => {
                let s = shell.read(cx);
                let title = s.title(cx);
                let stem = s.name();
                let file =
                    (show_file && !notebook::stem_matches_title(&stem, &title)).then_some(stem);
                (Some(title), file, s.error.clone())
            }
            _ => (None, None, self.error.clone()),
        };
        let title = title.filter(|_| named);
        let file = file.filter(|_| named);
        chrome::drag_area()
            .min_w_0()
            .overflow_hidden()
            .flex()
            .gap_2()
            .items_center()
            .text_color(style::muted())
            .children(title.map(|t| {
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(t)
            }))
            .children(file.map(|f| {
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .text_color(style::muted())
                    .child(format!("· {f}.org"))
            }))
            .children(error.map(|e| {
                div()
                    .id("error")
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_color(style::error())
                    .font_weight(FontWeight::MEDIUM)
                    .child(e)
            }))
    }

    /// `el` taking the header's keys: Tab and the arrows between the window's buttons, and Escape to the page.
    pub(super) fn header_keys<E: InteractiveElement>(&self, el: E, cx: &mut Context<Self>) -> E {
        el.key_context(HEADER)
            .on_action(cx.listener(|f, _: &NextControl, w, cx| f.next_control(1, w, cx)))
            .on_action(cx.listener(|f, _: &PrevControl, w, cx| f.next_control(-1, w, cx)))
            .on_action(cx.listener(|f, _: &FocusPage, w, cx| f.focus_page(w, cx)))
    }

    /// The page's header: Back and Forward unless the drawer, open over or beside it, has them in its own header at
    /// the same place, or their place where it is over them; the note's name; and the window's buttons.
    pub(super) fn header(
        &self,
        steps: bool,
        spaced: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        // Docked, the drawer's header names the note, at the place the page's would.
        let named = steps || spaced;
        let conflict = match &self.shown {
            Shown::Note(shell) if shell.read(cx).is_conflict(cx) => {
                Some(chrome::conflict(shell, cx))
            }
            _ => None,
        };
        let header = div().id("header");
        self.header_keys(header, cx)
            .h(chrome::HEADER_HEIGHT)
            .w_full()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .font_family(style::SANS)
            .text_size(px(13.))
            .when(steps, |d| d.child(self.steps(cx)))
            // Under the floating drawer, their place is kept, so the note's name does not move.
            .when(spaced, |d| d.child(div().flex_none().w(px(STEPS))))
            .child(self.title(named, true, cx))
            .children(conflict)
            .children(self.contract_button(cx))
            .child(self.window_controls(cx))
    }

    /// On a notebook's page, the button that contracts it to the notebook's note opened last, which it names.
    fn contract_button(&self, cx: &mut Context<Self>) -> Option<ui_kit::Button> {
        let note = self.contract_to(cx)?;
        let name = super::registry::indexed_note(&note, cx)
            .map(|n| n.title)
            .or_else(|| note.file_stem().map(|s| s.to_string_lossy().into_owned()))?;
        let pal = ui_kit::Palette {
            ink: style::muted(),
            ..style::palette()
        };
        let button = ui_kit::Button::new("contract", "", pal)
            .icon(ui_kit::Icon::Minimize)
            .label("Back to the note")
            .about(format!("Back to {name}"))
            .min_w(px(36.))
            .h(px(28.))
            .on_click(cx.listener(|f, _, window, cx| f.contract(window, cx)));
        Some(button)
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
