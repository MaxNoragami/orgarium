//! A one-line text field: GPUI Kit's headless input, framed in the palette, with the focus ring while it has the keys.
use crate::Palette;
use gpui::{App, Entity, Focusable, IntoElement, ParentElement, Styled, Window, div, px};
/// The field's Escape, which it passes on when it has nothing of its own to undo, such as a selection.
pub use gpui_base::input::Escape;
use gpui_base::input::{Input, InputEditorStyle};
pub use gpui_base::input::{InputEvent, InputState};

/// Apply `p` to an [`InputState`] so its text, caret, placeholder, and selection highlight match the palette.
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

/// The field for `state`, in the colours and face of `p`.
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

pub fn title_field(
    state: &Entity<InputState>,
    p: &Palette,
    size: f32,
    cx: &mut App,
) -> impl IntoElement {
    apply_style(state, p, cx);
    div()
        .w_full()
        .font_family(p.font)
        .text_size(px(size))
        .text_color(p.ink)
        .child(Input::new(state))
}

/// How far a name typed in place sits in from its ring: the ring's 1 px and this make the text stay where it was.
const IN_PLACE_PAD: f32 = 3.;

/// The field for a name typed in its place, as in a list's row: the text stays where the name was, a thin ring
/// hugs it, and it fits inside the row.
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
