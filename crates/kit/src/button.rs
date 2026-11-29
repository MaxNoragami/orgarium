//! A button: an action, or one choice among others shown in a pastel tint.
//! Built on GPUI Kit's headless button, which brings focus, Enter and
//! Space, and the accessible role.
use crate::{Palette, probe, tooltip::tip};
use gpui::{
    App, BoxShadow, ClickEvent, FocusHandle, FontWeight, Hsla, InteractiveElement, IntoElement,
    ParentElement, Refineable, RenderOnce, Role, SharedString, StatefulInteractiveElement,
    StyleRefinement, Styled, Window, accesskit::Toggled, div, prelude::FluentBuilder, px,
    transparent_black,
};
use std::rc::Rc;

/// Key context of a focused button: Enter and Space are its own.
pub const BUTTON: &str = "KitButton";

pub(crate) type Handler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// How loud a button is: the one main action, or everything else.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Quiet,
    Primary,
}

#[derive(IntoElement)]
pub struct Button {
    id: SharedString,
    text: SharedString,
    label: Option<SharedString>,
    about: Option<SharedString>,
    detail: Option<SharedString>,
    tone: Tone,
    pub(crate) on: bool,
    pointed: bool,
    disabled: bool,
    grow: bool,
    expanded: Option<bool>,
    pub(crate) tab_stop: bool,
    focusable: bool,
    pub(crate) role: Role,
    tint: Option<(Hsla, Hsla)>,
    palette: Palette,
    pub(crate) focus: Option<FocusHandle>,
    pub(crate) handler: Option<Handler>,
    style: StyleRefinement,
}

impl Styled for Button {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl Button {
    /// A button named `id` (for playbooks and checks) showing `text`.
    pub fn new(
        id: impl Into<SharedString>,
        text: impl Into<SharedString>,
        palette: Palette,
    ) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            label: None,
            about: None,
            detail: None,
            tone: Tone::Quiet,
            on: false,
            pointed: false,
            disabled: false,
            grow: false,
            expanded: None,
            tab_stop: true,
            focusable: true,
            role: Role::Button,
            tint: None,
            palette,
            focus: None,
            handler: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn primary(mut self) -> Self {
        self.tone = Tone::Primary;
        self
    }

    /// Show it chosen: the current state, a picked option, the open tab.
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }

    /// Highlighted by the keyboard in a list.
    pub fn pointed(mut self, pointed: bool) -> Self {
        self.pointed = pointed;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Share a row's width equally with its siblings.
    pub fn grow(mut self) -> Self {
        self.grow = true;
        self
    }

    /// The accessible name, when the text is a glyph or a value.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// What it does: a tooltip and the accessible description.
    pub fn about(mut self, about: impl Into<SharedString>) -> Self {
        self.about = Some(about.into());
        self
    }

    /// Secondary text at the right end.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// The tint when chosen: text and background, as the state chips.
    pub fn tint(mut self, tint: (Hsla, Hsla)) -> Self {
        self.tint = Some(tint);
        self
    }

    pub fn role(mut self, role: Role) -> Self {
        self.role = role;
        self
    }

    /// For a button that opens a popover: whether it is open; open, it shows no tooltip.
    pub fn expanded(mut self, open: bool) -> Self {
        self.expanded = Some(open);
        self
    }

    /// Whether Tab stops on it; it can still take focus otherwise.
    pub fn tab_stop(mut self, tab_stop: bool) -> Self {
        self.tab_stop = tab_stop;
        self
    }

    /// Whether a press moves focus onto it; a list row leaves it on the list.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// What a click, Enter or Space does.
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.handler = Some(Rc::new(f));
        self
    }

    /// Text and background for the button's state.
    fn colors(&self) -> (Hsla, Hsla, Hsla) {
        let p = self.palette;
        let (fg, tint) = self.tint.unwrap_or(p.chosen);
        // A choice with its own tint keeps its color when not chosen.
        let ink = if self.tint.is_some() { fg } else { p.ink };
        match (self.tone, self.on, self.pointed) {
            _ if self.disabled => (p.faint, transparent_black(), transparent_black()),
            (Tone::Primary, ..) => (p.on_accent, p.accent, p.accent.opacity(0.85)),
            (_, true, _) => (fg, tint, tint),
            (_, false, true) => (ink, p.hover, p.hover),
            (_, false, false) => (ink, transparent_black(), p.hover),
        }
    }
}

/// The focus ring: a 2 px band of `color` around the button.
fn ring(color: Hsla) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color,
        offset: gpui::point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(2.),
        inset: false,
    }]
}

impl RenderOnce for Button {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let p = self.palette;
        let (fg, bg, hover) = self.colors();
        let strong = self.on || self.tone == Tone::Primary;
        let label = self.label.clone().unwrap_or_else(|| self.text.clone());
        let mut b = gpui_base::Button::new(self.id.clone())
            .role(self.role)
            .accessibility_label(label)
            .disabled(self.disabled)
            .tab_stop(self.tab_stop)
            .focusable(self.focusable)
            .when(self.focusable, |b| b.key_context(BUTTON))
            .child(probe(self.id.clone()))
            .min_h(px(24.))
            .min_w(px(24.))
            .px(px(if self.grow { 4. } else { 8. }))
            .gap_3()
            .rounded(px(6.))
            .font_family(p.font)
            .text_size(px(if self.grow { 12. } else { 13. }))
            .text_color(fg)
            .bg(bg)
            .when(strong, |b| b.font_weight(FontWeight::MEDIUM))
            .when(!self.disabled, |b| {
                b.hover(move |s| s.bg(hover))
                    .active(move |s| s.opacity(0.8))
                    .focus_visible(move |s| s.shadow(ring(p.accent)))
            })
            .when(self.grow, |b| {
                b.flex_1()
                    .flex_basis(px(0.))
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
            })
            .when_some(self.focus, |b, f| b.track_focus(&f))
            .when_some(self.expanded, |b, open| b.aria_expanded(open))
            .when_some(self.about.clone(), |b, about| {
                let open = self.expanded == Some(true);
                b.aria_description(about.clone())
                    .when(!open, |b| b.tooltip(tip(about, p)))
            })
            .when_some(self.handler, |b, f| b.on_click(move |e, w, cx| f(e, w, cx)));
        b = match self.role {
            Role::RadioButton | Role::MenuItemRadio => b.aria_toggled(if self.on {
                Toggled::True
            } else {
                Toggled::False
            }),
            Role::Tab | Role::ListBoxOption => b.aria_selected(self.on),
            _ => b,
        };
        b.style().refine(&self.style);
        match self.detail {
            Some(detail) => b
                .justify_between()
                .child(self.text)
                .child(div().text_size(px(12.)).text_color(p.muted).child(detail)),
            None => b.child(self.text),
        }
    }
}
