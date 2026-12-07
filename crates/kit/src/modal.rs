//! A modal card over a dimmed window. Escape or a press outside the card calls `on_close`; Tab and the arrows
//! cycle focus among the card's `stops`. The caller focuses one of the stops when it opens the modal. With
//! `close_button`, a × in the top-right corner closes it too.
use crate::{Button, Icon, Palette, card};
use gpui::{
    App, Div, FocusHandle, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels,
    RenderOnce, SharedString, Styled, Window, actions, div, px, relative,
};
use std::rc::Rc;

actions!(kit_modal, [Dismiss, Next, Prev]);

/// Key context of an open modal.
pub const MODAL: &str = "KitModal";

type OnClose = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Modal {
    id: &'static str,
    label: SharedString,
    palette: Palette,
    width: Pixels,
    stops: Vec<FocusHandle>,
    on_close: Option<OnClose>,
    close: Option<FocusHandle>,
    children: Vec<gpui::AnyElement>,
}

/// A modal card named `id`, read out as a dialog called `label`.
pub fn modal(id: &'static str, label: impl Into<SharedString>, palette: Palette) -> Modal {
    Modal {
        id,
        label: label.into(),
        palette,
        width: px(440.),
        stops: Vec::new(),
        on_close: None,
        close: None,
        children: Vec::new(),
    }
}

impl Modal {
    pub fn width(mut self, width: Pixels) -> Self {
        self.width = width;
        self
    }

    /// The focusable controls in the card, in Tab order.
    pub fn stops(mut self, stops: Vec<FocusHandle>) -> Self {
        self.stops = stops;
        self
    }

    /// Show a × in the top-right corner, focused through `focus`, that closes the modal. Include `focus` in `stops`.
    pub fn close_button(mut self, focus: FocusHandle) -> Self {
        self.close = Some(focus);
        self
    }

    pub fn on_close(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }
}

impl ParentElement for Modal {
    fn extend(&mut self, elements: impl IntoIterator<Item = gpui::AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Modal {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let p = self.palette;
        let corner = self.close.map(|focus| {
            let close = self.on_close.clone();
            let ghost = Palette { ink: p.muted, ..p };
            div().absolute().top(px(8.)).right(px(8.)).child(
                Button::new(format!("{}-close", self.id), "", ghost)
                    .icon(Icon::X)
                    .label("Close")
                    .track_focus(&focus)
                    .on_click(move |_, window, cx| {
                        if let Some(f) = &close {
                            f(window, cx)
                        }
                    }),
            )
        });
        let body = card(crate::dialog(self.id, self.label), &p)
            .relative()
            .w(self.width)
            .max_w(relative(0.9))
            .max_h(relative(0.9))
            .p(px(20.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .font_family(p.font)
            // Presses inside the card do not reach the scrim behind it.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(self.children)
            .children(corner);
        let (close, by_key) = (self.on_close.clone(), self.on_close);
        let next = Rc::new(self.stops);
        let back = Rc::clone(&next);
        scrim(&p)
            .key_context(MODAL)
            .on_action(move |_: &Dismiss, window, cx| {
                if let Some(f) = &by_key {
                    f(window, cx)
                }
            })
            .on_action(move |_: &Next, window, cx| step_focus(&next, 1, window, cx))
            .on_action(move |_: &Prev, window, cx| step_focus(&back, -1, window, cx))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                if let Some(f) = &close {
                    f(window, cx)
                }
            })
            .child(body)
    }
}

/// The dimmed layer over the whole window that holds a centred card and takes every press.
pub(crate) fn scrim(p: &Palette) -> Div {
    div()
        .occlude()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(p.ink.opacity(0.22))
}

/// Move focus `by` one stop, wrapping. With no stop focused, go to the first or last.
pub(crate) fn step_focus(stops: &[FocusHandle], by: isize, window: &mut Window, cx: &mut App) {
    let n = stops.len() as isize;
    if n == 0 {
        return;
    }
    let next = match stops.iter().position(|s| s.is_focused(window)) {
        Some(k) => (k as isize + by).rem_euclid(n),
        None if by > 0 => 0,
        None => n - 1,
    };
    window.focus(&stops[next as usize], cx);
}
