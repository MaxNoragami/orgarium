use gpui::{Div, FontWeight, Hsla, ParentElement, SharedString, Styled, div, px};

pub const HEIGHT: f32 = 21.;
pub const LABEL: f32 = 12.;
pub const RADIUS: f32 = 5.;
pub const PAD: f32 = 7.;
pub const GAP: f32 = 6.;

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
