//! A binder's tab: a strip in a notebook's pastel at the spine's edge, with the notebook's name turned down it. It
//! slides out a little under the pointer, and the open one stands out furthest, edged in the notebook's deeper shade.
use crate::{Palette, Probed, tooltip::tip};
use gpui::{
    App, ClickEvent, Hsla, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use std::rc::Rc;

/// The name's size, and the most of its length a tab shows.
pub const TEXT: f32 = 11.;
pub const ROOM: f32 = 120.;
/// The space around the name: across the tab, and at its ends.
const ACROSS: f32 = 4.;
const ENDS: f32 = 10.;
/// How much further a tab stands out under the pointer, and open.
const HOVER: f32 = 3.;
const OPEN: f32 = 6.;

type Handler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct BinderTab {
    id: SharedString,
    name: SharedString,
    about: Option<SharedString>,
    tint: (Hsla, Hsla),
    open: bool,
    p: Palette,
    font: Option<&'static [u8]>,
    handler: Option<Handler>,
}

/// The tab named `id` of the notebook `name`, in `tint`: its deeper shade and its pastel.
pub fn binder_tab(
    id: impl Into<SharedString>,
    name: impl Into<SharedString>,
    tint: (Hsla, Hsla),
    p: Palette,
) -> BinderTab {
    BinderTab {
        id: id.into(),
        name: name.into(),
        about: None,
        tint,
        open: false,
        p,
        font: None,
        handler: None,
    }
}

impl BinderTab {
    /// The notebook it stands for is open beside it.
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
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
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (deep, pastel) = self.tint;
        let tip_text = self.about.clone().unwrap_or_else(|| self.name.clone());
        let id = self.id.clone();
        let open = self.open;
        let label = self
            .font
            .and_then(|f| crate::sideways(f, &self.name, TEXT, ROOM, deep));
        let turned = self
            .font
            .and_then(|f| crate::sideways::turn(f, &self.name, TEXT, ROOM));
        let (across, along) = turned.map_or((10., 16.), |t| (t.width, t.height));
        let rest = across + 2. * ACROSS;
        gpui_base::Button::new(self.id.clone())
            .role(Role::Tab)
            .accessibility_label(self.name.clone())
            .aria_selected(open)
            .focusable(false)
            .tab_stop(false)
            .probe(move || id.clone())
            .relative()
            .h(px(along + 2. * ENDS))
            .w(px(if open { rest + OPEN } else { rest }))
            .flex()
            .items_center()
            .justify_center()
            .rounded_l(px(5.))
            .bg(pastel)
            .when(!open, |b| b.hover(move |s| s.w(px(rest + HOVER))))
            .when(open, |b| {
                let edge = div().absolute().left_0().top_0().bottom_0().w(px(3.));
                b.child(edge.rounded_l(px(5.)).bg(deep))
            })
            .children(label)
            .active(|s| s.opacity(0.85))
            .tooltip(tip(tip_text, self.p))
            .when_some(self.handler, |b, f| b.on_click(move |e, w, cx| f(e, w, cx)))
    }
}
