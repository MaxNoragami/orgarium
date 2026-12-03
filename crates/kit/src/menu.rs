//! An anchored list of choices; the chosen one takes its tint as a fill.
use crate::{Palette, Probed, button::Button, raised};
use gpui::{
    AnyElement, Div, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels, Point, Role,
    SharedString, Stateful, StatefulInteractiveElement, Styled, anchored, deferred, px,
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
            .child(list.probe("menu").surfaced().occlude()),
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
