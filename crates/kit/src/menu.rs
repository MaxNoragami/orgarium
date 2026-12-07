//! An anchored list of choices, the chosen one in its tint as a fill, and a menu of commands at a point.
use crate::{Close, Down, Palette, Pick, Probed, Up, button::Button, raised};
use gpui::{
    AnyElement, Context, Div, EventEmitter, FocusHandle, Hsla, InteractiveElement, IntoElement,
    ParentElement, Pixels, Point, Render, Role, SharedString, Stateful, StatefulInteractiveElement,
    Styled, Window, anchored, deferred, px,
};

/// A popover at `at` holding `list`, the caller's focused list of choices.
pub fn popover(
    list: Stateful<Div>,
    at: Point<Pixels>,
    name: &'static str,
    palette: Palette,
) -> AnyElement {
    let list = raised(list, &palette)
        .role(Role::Menu)
        .aria_label(name)
        .min_w(px(112.))
        .p(px(3.))
        .gap(px(1.))
        .flex()
        .flex_col()
        .font_family(palette.font)
        .text_size(px(13.))
        .text_color(palette.ink);
    deferred(
        anchored()
            .position(at)
            .snap_to_window_with_margin(px(8.))
            .child(list.probe("menu").surfaced().block_mouse_except_scroll()),
    )
    .into_any_element()
}

/// A row of a menu: `on` is the current value, `pointed` the keyboard's.
pub fn choice(
    label: SharedString,
    tint: (Hsla, Hsla),
    on: bool,
    pointed: bool,
    palette: Palette,
) -> Button {
    let id = SharedString::from(format!("menu-{label}"));
    Button::new(id, label, palette)
        .role(Role::MenuItemRadio)
        .focusable(false)
        .tint(tint)
        .on(on)
        .pointed(pointed)
        .justify_start()
}

/// A command in a menu, named `menu-{label}`. A disabled one is drawn
/// muted and takes no click.
pub fn command(label: SharedString, enabled: bool, pointed: bool, palette: Palette) -> Button {
    let id = SharedString::from(format!("menu-{label}"));
    Button::new(id, label, palette)
        .role(Role::MenuItem)
        .focusable(false)
        .disabled(!enabled)
        .pointed(pointed && enabled)
        .justify_start()
}

/// What the person did with a [`Commands`] menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuEvent {
    /// The command at this index, by click, Enter, or Space.
    Picked(usize),
    /// Escape, or a press outside the menu.
    Closed,
}

/// A menu of commands at a point, with the keys while it is open: Up and Down point, Enter picks, Escape closes.
pub struct Commands {
    name: &'static str,
    items: Vec<(SharedString, bool)>,
    at: Point<Pixels>,
    pointed: Option<usize>,
    focus: FocusHandle,
    palette: Palette,
}

impl EventEmitter<MenuEvent> for Commands {}

impl Commands {
    /// A menu named `name` of `items`, each a label and whether it can be picked, opened at `at` with the keys.
    pub fn new(
        name: &'static str,
        items: Vec<(SharedString, bool)>,
        at: Point<Pixels>,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        let f = focus.clone();
        window.defer(cx, move |window, cx| window.focus(&f, cx));
        Commands {
            name,
            items,
            at,
            pointed: None,
            focus,
            palette,
        }
    }

    fn pick(&mut self, n: usize, cx: &mut Context<Self>) {
        if self.items.get(n).is_some_and(|(_, on)| *on) {
            cx.emit(MenuEvent::Picked(n));
        }
    }

    /// Point at the next command that can be picked, `by` one either way, wrapping.
    fn point(&mut self, by: isize, cx: &mut Context<Self>) {
        let n = self.items.len() as isize;
        let mut at = self
            .pointed
            .map_or(if by > 0 { -1 } else { n }, |p| p as isize);
        for _ in 0..n {
            at = (at + by).rem_euclid(n);
            if self.items[at as usize].1 {
                self.pointed = Some(at as usize);
                break;
            }
        }
        cx.notify();
    }
}

impl Render for Commands {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = gpui::div()
            .id("commands")
            .key_context(crate::dropdown::LIST)
            .track_focus(&self.focus)
            .on_action(cx.listener(|m, _: &Up, _, cx| m.point(-1, cx)))
            .on_action(cx.listener(|m, _: &Down, _, cx| m.point(1, cx)))
            .on_action(cx.listener(|m, _: &Pick, _, cx| {
                if let Some(n) = m.pointed {
                    m.pick(n, cx);
                }
            }))
            .on_action(cx.listener(|_, _: &Close, _, cx| cx.emit(MenuEvent::Closed)))
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(MenuEvent::Closed)));
        for (n, (label, on)) in self.items.iter().enumerate() {
            let row = command(label.clone(), *on, self.pointed == Some(n), self.palette);
            list = list.child(row.on_click(cx.listener(move |m, _, _, cx| m.pick(n, cx))));
        }
        popover(list, self.at, self.name, self.palette)
    }
}
