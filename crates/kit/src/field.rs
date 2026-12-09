use crate::Palette;
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, Focusable, InteractiveElement, IntoElement,
    ParentElement, SharedString, Styled, Subscription, Window, anchored, deferred, div, px,
};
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hint {
    pub what: SharedString,
    pub enter: SharedString,
    pub escape: SharedString,
}

impl Hint {
    pub fn new(
        what: impl Into<SharedString>,
        enter: impl Into<SharedString>,
        escape: impl Into<SharedString>,
    ) -> Self {
        Hint {
            what: what.into(),
            enter: enter.into(),
            escape: escape.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptEvent {
    Commit(String),
    Cancel,
}

pub struct Prompt {
    pub input: Entity<InputState>,
    hint: Hint,
    answered: bool,
    _events: Subscription,
}

impl EventEmitter<PromptEvent> for Prompt {}

impl Prompt {
    pub fn new(text: &str, hint: Hint, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(hint.what.clone()));
        input.update(cx, |i, cx| {
            i.set_value(text.to_owned(), window, cx);
            i.focus(window, cx);
            i.select_all(window, cx);
        });
        let _events = cx.subscribe_in(&input, window, |p, input, e: &InputEvent, _, cx| {
            if matches!(e, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                let text = input.read(cx).value().trim().to_owned();
                p.answer(PromptEvent::Commit(text), cx);
            }
        });
        Prompt {
            input,
            hint,
            answered: false,
            _events,
        }
    }

    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        self.answer(PromptEvent::Cancel, cx);
    }

    fn answer(&mut self, event: PromptEvent, cx: &mut Context<Self>) {
        if !std::mem::replace(&mut self.answered, true) {
            cx.emit(event);
        }
    }
}

pub fn prompt(prompt: &Entity<Prompt>, p: &Palette, cx: &mut App) -> impl IntoElement {
    let (input, hint) = {
        let prompt = prompt.read(cx);
        (prompt.input.clone(), prompt.hint.clone())
    };
    apply_style(&input, p, cx);
    let keys = format!("Enter {} \u{b7} Esc {}", hint.enter, hint.escape);
    let caption = crate::raised(div(), p)
        .px(px(6.))
        .py(px(2.))
        .whitespace_nowrap()
        .text_size(px(11.))
        .text_color(p.muted)
        .child(keys);
    let caption = div().absolute().top_full().left_0().pt(px(3.)).child(
        deferred(anchored().snap_to_window_with_margin(px(8.)).child(caption)).with_priority(1),
    );
    let cancel = prompt.downgrade();
    div()
        .relative()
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
        .on_action(move |_: &Escape, _, cx| {
            _ = cancel.update(cx, |p, cx| p.cancel(cx));
        })
        .child(Input::new(&input))
        .child(caption)
}
