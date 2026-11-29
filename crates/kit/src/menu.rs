//! An anchored list of choices with pastel tints for selected items.
use gpui::{
    AnyElement, Div, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels, Point, Role,
    SharedString, Stateful, StatefulInteractiveElement, Styled, anchored, deferred, div,
    prelude::FluentBuilder, px,
};

pub struct Colors {
    pub paper: Hsla,
    pub ink: Hsla,
    pub edge: Hsla,
    pub font: &'static str,
}

pub fn popover(
    list: Stateful<Div>,
    at: Point<Pixels>,
    name: &'static str,
    colors: Colors,
) -> AnyElement {
    let list = list
        .role(Role::Menu)
        .aria_label(name)
        .min_w(px(112.))
        .p(px(3.))
        .gap(px(1.))
        .flex()
        .flex_col()
        .bg(colors.paper)
        .border_1()
        .border_color(colors.edge)
        .rounded(px(8.))
        .shadow_lg()
        .font_family(colors.font)
        .text_size(px(13.))
        .text_color(colors.ink);
    deferred(
        anchored()
            .position(at)
            .snap_to_window_with_margin(px(8.))
            .child(list.child(crate::probe("menu")).occlude()),
    )
    .into_any_element()
}

pub fn choice(
    label: SharedString,
    (fg, tint): (Hsla, Hsla),
    on: bool,
    pointed: bool,
    hover: Hsla,
) -> Stateful<Div> {
    let id = SharedString::from(format!("menu-{label}"));
    div()
        .id(id.clone())
        .child(crate::probe(id))
        .role(Role::MenuItemRadio)
        .aria_label(label.clone())
        .px_2()
        .min_h(px(24.))
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .rounded(px(5.))
        .cursor_pointer()
        .text_size(px(12.))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(fg)
        .when(on, |d| d.bg(tint))
        .when(pointed && !on, |d| d.bg(hover))
        .hover(move |d| d.bg(tint))
        .child(label)
        .child(div().w(px(10.)).child(if on { "✓" } else { "" }))
}

/// A command in a menu, named `menu-{label}`. A disabled one is drawn
/// muted and takes no hover; the caller gives it no click.
pub fn command(
    label: SharedString,
    enabled: bool,
    pointed: bool,
    (ink, muted, hover): (Hsla, Hsla, Hsla),
) -> Stateful<Div> {
    let id = SharedString::from(format!("menu-{label}"));
    div()
        .id(id.clone())
        .child(crate::probe(id))
        .role(Role::MenuItem)
        .aria_label(label.clone())
        .px_2()
        .min_h(px(24.))
        .flex()
        .items_center()
        .rounded(px(5.))
        .text_size(px(12.))
        .text_color(if enabled { ink } else { muted })
        .when(enabled, |d| d.cursor_pointer().hover(move |d| d.bg(hover)))
        .when(enabled && pointed, |d| d.bg(hover))
        .child(label)
}
