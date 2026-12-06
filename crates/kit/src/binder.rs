//! A binder's tab: a strip in a notebook's pastel against the window's left edge. Expanded, as the open notebook's
//! or under the pointer, it reaches across the spine and shows the notebook's name, turned down it; the width moves
//! there and back as a transition, so a tab coming out and another going back in cross over.
use crate::{Palette, Probed, tooltip::tip};
use gpui::{
    App, ClickEvent, Hsla, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, ease_out_quint, prelude::FluentBuilder, px,
};
use gpui_base::motion::{Transition, transition};
use std::rc::Rc;
use std::time::Duration;

/// The name's size, and the most of its length a tab shows.
pub const TEXT: f32 = 11.;
pub const ROOM: f32 = 120.;
/// How much of a retracted tab shows.
pub const RETRACTED: f32 = 8.;
/// How long a tab takes to come out or go back.
pub const MOVE: Duration = Duration::from_millis(180);
/// The space at a tab's ends, around the name.
const ENDS: f32 = 10.;

type Handler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct BinderTab {
    id: SharedString,
    name: SharedString,
    about: Option<SharedString>,
    tint: (Hsla, Hsla),
    open: bool,
    expanded: bool,
    width: f32,
    p: Palette,
    font: Option<&'static [u8]>,
    handler: Option<Handler>,
}

/// The tab named `id` of the notebook `name`, in `tint`: its deeper shade and its pastel; `width` px wide expanded.
pub fn binder_tab(
    id: impl Into<SharedString>,
    name: impl Into<SharedString>,
    tint: (Hsla, Hsla),
    width: f32,
    p: Palette,
) -> BinderTab {
    BinderTab {
        id: id.into(),
        name: name.into(),
        about: None,
        tint,
        open: false,
        expanded: false,
        width,
        p,
        font: None,
        handler: None,
    }
}

impl BinderTab {
    /// The notebook it stands for is the open one, for a screen reader.
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// Reach across the spine and show the name.
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    /// Draw the name, turned, in the face `font`; without one the tab is a plain strip.
    pub fn font(mut self, font: &'static [u8]) -> Self {
        self.font = Some(font);
        self
    }

    /// Its tooltip, in place of the name.
    pub fn about(mut self, about: impl Into<SharedString>) -> Self {
        self.about = Some(about.into());
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.handler = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for BinderTab {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (deep, pastel) = self.tint;
        let tip_text = self.about.clone().unwrap_or_else(|| self.name.clone());
        let id = self.id.clone();
        let turned = (self.font).and_then(|f| crate::sideways::turn(f, &self.name, TEXT, ROOM));
        let (across, along) = turned.as_ref().map_or((0., 16.), |t| (t.width, t.height));
        let label = (self.font).and_then(|f| crate::sideways(f, &self.name, TEXT, ROOM, deep));
        let target = if self.expanded { self.width } else { RETRACTED };
        let policy = Transition::new(MOVE).ease(ease_out_quint());
        let width = transition((self.id.clone(), "width"), px(target), policy, window, cx);
        // The name stays put inside the tab, so the width uncovers it rather than moving it.
        let name = div()
            .absolute()
            .top(px(ENDS))
            .left(px((self.width - across) / 2.))
            .children(label);
        gpui_base::Button::new(self.id.clone())
            .role(Role::Tab)
            .accessibility_label(self.name.clone())
            .aria_selected(self.open)
            .aria_expanded(self.expanded)
            .focusable(false)
            .tab_stop(false)
            .probe(move || id.clone())
            .relative()
            .overflow_hidden()
            .h(px(along + 2. * ENDS))
            .w(width)
            .rounded_r(px(6.))
            .bg(pastel)
            .child(name)
            .active(|s| s.opacity(0.85))
            .tooltip(tip(tip_text, self.p))
            .when_some(self.handler, |b, f| b.on_click(move |e, w, cx| f(e, w, cx)))
    }
}
