use crate::Palette;
use gpui::{App, Entity, Focusable, IntoElement, ParentElement, Styled, Window, div, px};
pub use gpui_base::input::Escape;
use gpui_base::input::{Input, InputEditorStyle};
pub use gpui_base::input::{InputEvent, InputState};

pub(crate) fn apply_style(state: &Entity<InputState>, p: &Palette, cx: &mut App) {
    let style = InputEditorStyle {
        foreground: p.ink,
        muted_foreground: p.muted,
        background: p.paper,
        border: p.edge,
        selection: p.ring.opacity(0.28),
        caret: p.ink,
        ..InputEditorStyle::default()
    };
    state.update(cx, |s, _| s.set_editor_style(style));
}

pub fn field(
    state: &Entity<InputState>,
    p: &Palette,
    window: &Window,
    cx: &mut App,
) -> impl IntoElement {
    apply_style(state, p, cx);
    let focused = state.read(cx).focus_handle(cx).is_focused(window);
    div()
        .w_full()
        .h(px(30.))
        .px(px(8.))
        .flex()
        .items_center()
        .rounded(px(crate::RADIUS))
        .border_1()
        .border_color(if focused { p.ring } else { p.edge })
        .bg(p.paper)
        .font_family(p.font)
        .text_size(px(13.))
        .text_color(p.ink)
        .child(Input::new(state))
}

const IN_PLACE_PAD: f32 = 3.;

pub fn in_place(state: &Entity<InputState>, p: &Palette) -> impl IntoElement {
    div()
        .flex_1()
        .min_w(px(80.))
        .max_w(px(320.))
        .h(px(22.))
        .ml(px(-(IN_PLACE_PAD + 1.)))
        .px(px(IN_PLACE_PAD))
        .flex()
        .items_center()
        .rounded(px(4.))
        .border_1()
        .border_color(p.ring)
        .bg(p.paper)
        .font_family(p.font)
        .text_size(px(13.))
        .text_color(p.ink)
        .child(Input::new(state))
}
