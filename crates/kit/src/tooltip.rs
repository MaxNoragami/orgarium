//! Tooltips: a short note shown on hover, where explanations go.
use crate::{Palette, Probed};
use gpui::{
    AnyView, App, AppContext, Context, InteractiveElement, IntoElement, ParentElement, Render,
    Role, SharedString, StatefulInteractiveElement, Styled, StyledText, Window, div, px,
};
use std::panic::AssertUnwindSafe;

/// The note a tooltip shows.
pub struct Tip {
    text: SharedString,
    palette: Palette,
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let text = StyledText::new(self.text.clone());
        let laid = text.layout().clone();
        crate::raised(div(), &p)
            .id("tooltip")
            .role(Role::Tooltip)
            .max_w(px(260.))
            .px_2()
            .py_1()
            .text_color(p.ink)
            .font_family(p.font)
            .text_size(px(12.))
            .surfaced()
            .note(|| "tooltip".into())
            .child(text)
            .painted_note(move || {
                let laid = std::panic::catch_unwind(AssertUnwindSafe(|| laid.text()));
                laid.ok().map(|t| format!("tooltip: {t}").into())
            })
    }
}

/// A tooltip builder for `text`, for an element's `.tooltip(…)`.
pub fn tip(
    text: impl Into<SharedString>,
    palette: Palette,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_, cx| {
        let text = text.clone();
        cx.new(|_| Tip { text, palette }).into()
    }
}
