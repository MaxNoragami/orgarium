//! The header's buttons and how the keyboard reaches them: F6 moves between the page and the header, and Tab and the arrows move between its buttons.
use super::{Shell, history::Step};
use gpui::{
    App, Context, FocusHandle, Focusable, FontWeight, InteractiveElement, IntoElement, KeyBinding,
    MouseButton, ParentElement, Pixels, SharedString, Styled, Window, actions, div, px,
};
use note_page::style;

const HEADER_HEIGHT: Pixels = px(40.);

actions!(app, [SwitchFocus, FocusPage, NextControl, PrevControl]);

/// Key context of the header.
pub const HEADER: &str = "Header";

/// The header's buttons, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Back,
    Forward,
    Minimize,
    Maximize,
    Close,
}

impl Control {
    pub const ALL: [Control; 5] = [
        Control::Back,
        Control::Forward,
        Control::Minimize,
        Control::Maximize,
        Control::Close,
    ];

    /// The button's name, for tests and checks.
    pub fn id(self) -> &'static str {
        match self {
            Control::Back => "back",
            Control::Forward => "forward",
            Control::Minimize => "minimize",
            Control::Maximize => "maximize",
            Control::Close => "close",
        }
    }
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

impl Shell {
    /// Whether `control` can be pressed now.
    pub fn enabled(&self, control: Control) -> bool {
        match control {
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

    /// F6: from the page to the header's first button that works, and from the header back to the page; nothing while the page has a menu, the picker, or the link field open, which keep the keys.
    pub fn switch_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page.read(cx).has_overlay() {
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

    pub fn focus_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.page.focus_handle(cx), cx);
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

    /// Back and Forward, each with its key in the tooltip.
    fn steps(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let step = |shell: &Self, s: Step, control, icon, name| {
            shell
                .control(control, icon, name)
                .about(about(s))
                .on_click(cx.listener(move |shell, _, window, cx| shell.step(s, window, cx)))
        };
        div()
            .flex()
            .gap_1()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(step(
                self,
                Step::Back,
                Control::Back,
                ui_kit::Icon::ChevronLeft,
                "Back",
            ))
            .child(step(
                self,
                Step::Forward,
                Control::Forward,
                ui_kit::Icon::ChevronRight,
                "Forward",
            ))
    }

    pub(super) fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("header")
            .key_context(HEADER)
            .on_action(cx.listener(|s, _: &NextControl, w, cx| s.next_control(1, w, cx)))
            .on_action(cx.listener(|s, _: &PrevControl, w, cx| s.next_control(-1, w, cx)))
            .on_action(cx.listener(|s, _: &FocusPage, w, cx| s.focus_page(w, cx)))
            .h(HEADER_HEIGHT)
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .px_3()
            .font_family(style::SANS)
            .text_size(px(13.))
            .on_mouse_down(MouseButton::Left, |e, window, _| {
                if e.click_count == 2 {
                    window.zoom_window();
                } else {
                    window.start_window_move();
                }
            })
            .child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .text_color(style::muted())
                    .child(self.steps(cx))
                    .child(self.name())
                    .children(self.error.as_ref().map(|e| {
                        div()
                            .id("error")
                            .text_color(gpui::rgb(0xb3261e))
                            .font_weight(FontWeight::MEDIUM)
                            .child(e.clone())
                    }))
                    .children(self.conflict.then(|| self.conflict_actions(cx))),
            )
            .child(
                div()
                    .flex()
                    .gap_1()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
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
                            .on_click(cx.listener(|shell, _, window, cx| {
                                if shell.request_close(window, cx) {
                                    window.remove_window();
                                }
                            })),
                    ),
            )
    }

    /// Reload / Keep mine buttons shown when a dirty note conflicts with disk.
    fn conflict_actions(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = style::palette();
        div()
            .flex()
            .gap_1()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                ui_kit::Button::new("conflict-reload", "Reload", pal)
                    .h(px(24.))
                    .on_click(cx.listener(|s, _, w, cx| s.reload_from_disk(w, cx))),
            )
            .child(
                ui_kit::Button::new("conflict-keep", "Keep mine", pal)
                    .h(px(24.))
                    .on_click(cx.listener(|s, _, _, cx| s.keep_mine(cx))),
            )
    }
}
