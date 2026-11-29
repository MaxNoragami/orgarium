//! The right-click menu: Cut, Copy, Paste and Select all, each enabled
//! only when it would do something, as an anchored popover.
use super::view::TextPage;
use crate::{Cancel, Down, Enter, Up, style};
use gpui::{
    AnyElement, Context, FocusHandle, InteractiveElement, ParentElement, Pixels, Point,
    StatefulInteractiveElement, Window, div,
};
use org_text::Selection;

pub(crate) const COMMANDS: [&str; 4] = ["Cut", "Copy", "Paste", "Select all"];

pub(crate) struct ContextMenu {
    /// Where it opened, in the page.
    at: Point<Pixels>,
    enabled: [bool; 4],
    pointed: Option<usize>,
    focus: FocusHandle,
}

impl TextPage {
    /// A right press: inside the selection it stays, elsewhere the caret
    /// moves there first; then the menu opens at the pointer.
    pub(crate) fn context_press(
        &mut self,
        p: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu = None;
        self.picker = None;
        let at = self.layout.hit(self.to_page(p));
        let r = self.editor.sel.range();
        if self.editor.sel.is_empty() || at < r.start || at > r.end {
            self.editor.set_selection(Selection::caret(at));
            self.changed(false, cx);
            self.follow = false;
        }
        let some = !self.editor.sel.is_empty();
        let paste = cx.read_from_clipboard().and_then(|c| c.text()).is_some();
        let all = self.editor.sel.range() == (0..self.text().len());
        let focus = cx.focus_handle();
        let f = focus.clone();
        window.defer(cx, move |window, cx| window.focus(&f, cx));
        self.context = Some(ContextMenu {
            at: self.to_page(p),
            enabled: [some, some, paste, !self.text().is_empty() && !all],
            pointed: None,
            focus,
        });
        cx.notify();
    }

    /// Which commands the open menu offers, and whether each is enabled.
    pub fn context_commands(&self) -> Option<Vec<(&'static str, bool)>> {
        let m = self.context.as_ref()?;
        Some(COMMANDS.into_iter().zip(m.enabled).collect())
    }

    pub(crate) fn close_context(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.context = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn run_command(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        if !self.context.as_ref().is_some_and(|m| m.enabled[n]) {
            return;
        }
        self.close_context(window, cx);
        match n {
            0 => self.copy(true, cx),
            1 => self.copy(false, cx),
            2 => self.paste(cx),
            _ => self.select_all(cx),
        }
    }

    fn point_command(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(m) = self.context.as_mut() else {
            return;
        };
        let n = COMMANDS.len() as isize;
        let mut at = m
            .pointed
            .map_or(if by > 0 { -1 } else { n }, |p| p as isize);
        for _ in 0..n {
            at = (at + by).rem_euclid(n);
            if m.enabled[at as usize] {
                m.pointed = Some(at as usize);
                break;
            }
        }
        cx.notify();
    }

    pub(crate) fn context_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let m = self.context.as_ref()?;
        let mut list = div()
            .id("context-menu")
            .key_context("Menu")
            .track_focus(&m.focus)
            .on_action(cx.listener(|v, _: &Cancel, w, cx| v.close_context(w, cx)))
            .on_action(cx.listener(|v, _: &Up, _, cx| v.point_command(-1, cx)))
            .on_action(cx.listener(|v, _: &Down, _, cx| v.point_command(1, cx)))
            .on_action(cx.listener(|v, _: &Enter, w, cx| {
                if let Some(n) = v.context.as_ref().and_then(|m| m.pointed) {
                    v.run_command(n, w, cx);
                }
            }));
        let colors = (style::ink(), style::muted(), style::chip());
        for (n, label) in COMMANDS.into_iter().enumerate() {
            let on = m.enabled[n];
            let row = ui_kit::menu::command(label.into(), on, m.pointed == Some(n), colors);
            list = list.child(if on {
                row.on_click(cx.listener(move |v, _, w, cx| v.run_command(n, w, cx)))
            } else {
                row
            });
        }
        let colors = ui_kit::menu::Colors {
            paper: style::paper(),
            ink: style::ink(),
            edge: style::faint(),
            font: style::SANS,
        };
        Some(ui_kit::menu::popover(
            list,
            self.to_window(m.at),
            "Edit",
            colors,
        ))
    }
}
