//! A chip: a short label on a pale fill, as the editor draws a TODO, a priority, or a tag, and as a list draws tags.
use gpui::{Div, FontWeight, Hsla, ParentElement, SharedString, Styled, div, px};

pub const HEIGHT: f32 = 21.;
/// The size of a chip's label.
pub const LABEL: f32 = 12.;
pub const RADIUS: f32 = 5.;
/// The space on each side of a chip's label.
pub const PAD: f32 = 7.;
/// The space between two chips.
pub const GAP: f32 = 6.;

/// A chip reading `label`, in `fg` on `bg`.
pub fn chip(label: impl Into<SharedString>, (fg, bg): (Hsla, Hsla)) -> Div {
    div()
        .flex_none()
        .h(px(HEIGHT))
        .px(px(PAD))
        .flex()
        .items_center()
        .rounded(px(RADIUS))
        .bg(bg)
        .text_color(fg)
        .text_size(px(LABEL))
        .font_weight(FontWeight::MEDIUM)
        .child(label.into())
}
