//! A binder's tab: a strip in a notebook's pastel against the window's left edge. Expanded, as the open notebook's
//! or under the pointer, it reaches across the spine and shows the notebook's name, turned down it; the width moves
//! there and back as a transition, so a tab coming out and another going back in cross over. It has no tooltip: it
//! shows its name when it stands out, and a screen reader reads the name.
use crate::Probed;
use gpui::{
    App, Bounds, ClickEvent, Hsla, IntoElement, ParentElement, Path, PathBuilder, Pixels,
    RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div,
    ease_out_quint, point, prelude::FluentBuilder, px,
};
use gpui_base::motion::{Transition, transition};
use std::rc::Rc;
use std::time::Duration;

/// The name's size, and the most of its length a tab shows.
pub const TEXT: f32 = 11.;
pub const ROOM: f32 = 120.;
/// How much of a retracted tab shows.
pub const RETRACTED: f32 = 12.;
/// How long a tab takes to come out or go back.
pub const MOVE: Duration = Duration::from_millis(180);
/// The space at a tab's ends, around the name.
const ENDS: f32 = 10.;
/// How much of each outer corner is cut away, as on an index tab: a little across, more along the side, so the
/// outer edge tapers; and how softly the cuts meet the sides.
const CUT_ACROSS: f32 = 5.;
const CUT_ALONG: f32 = 12.;
const SOFT: f32 = 1.5;

type Handler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Which side a tab is fixed to: it is flat there, grows away from it, and has its cut corners on the other side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attach {
    /// The page's side, so the tab sticks out of the notes toward the window's edge, as a bookmark does.
    Page,
    /// The window's edge.
    Edge,
}

#[derive(IntoElement)]
pub struct BinderTab {
    id: SharedString,
    name: SharedString,
    tint: (Hsla, Hsla),
    open: bool,
    expanded: bool,
    attach: Attach,
    width: f32,
    font: Option<&'static [u8]>,
    handler: Option<Handler>,
}

/// The tab named `id` of the notebook `name`, in `tint`: its deeper shade and its pastel; `width` px wide expanded.
pub fn binder_tab(
    id: impl Into<SharedString>,
    name: impl Into<SharedString>,
    tint: (Hsla, Hsla),
    width: f32,
) -> BinderTab {
    BinderTab {
        id: id.into(),
        name: name.into(),
        tint,
        open: false,
        expanded: false,
        attach: Attach::Page,
        width,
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

    /// Fix the tab to `attach`, the page's side unless said otherwise.
    pub fn attach(mut self, attach: Attach) -> Self {
        self.attach = attach;
        self
    }

    /// Draw the name, turned, in the face `font`; without one the tab is a plain strip.
    pub fn font(mut self, font: &'static [u8]) -> Self {
        self.font = Some(font);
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
        let id = self.id.clone();
        let up = crate::sideways::Reading::Up;
        let turned = (self.font).and_then(|f| crate::sideways::turn(f, &self.name, TEXT, ROOM, up));
        let (across, along) = turned.as_ref().map_or((0., 16.), |t| (t.width, t.height));
        let label = (self.font).and_then(|f| crate::sideways(f, &self.name, TEXT, ROOM, up, deep));
        let attach = self.attach;
        let target = if self.expanded { self.width } else { RETRACTED };
        let policy = Transition::new(MOVE).ease(ease_out_quint());
        let width = transition((self.id.clone(), "width"), px(target), policy, window, cx);
        // The name stays put inside the tab, so the width uncovers it rather than moving it.
        let inset = px((self.width - across) / 2.);
        let name = div().absolute().top(px(ENDS)).children(label);
        let name = match attach {
            Attach::Page => name.right(inset),
            Attach::Edge => name.left(inset),
        };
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
            .child(
                canvas(
                    |_, _, _| {},
                    move |b, _, window, _| {
                        if let Some(path) = shape(b, attach) {
                            window.paint_path(path, pastel);
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(name)
            .active(|s| s.opacity(0.85))
            .when_some(self.handler, |b, f| b.on_click(move |e, w, cx| f(e, w, cx)))
    }
}

/// The tab's outline in `b`: flat on the side it is fixed to, its free edge tapering to cut corners, each joint
/// softened by a short curve.
fn shape(b: Bounds<Pixels>, attach: Attach) -> Option<Path<Pixels>> {
    let (x, y, w, h) = (b.left(), b.top(), b.size.width, b.size.height);
    // Drawn flat on the left, then mirrored when the tab is fixed on its right.
    let at = |px_: Pixels, py: Pixels| match attach {
        Attach::Edge => point(px_, py),
        Attach::Page => point(x + x + w - px_, py),
    };
    let across = px(CUT_ACROSS).min(w * 0.45);
    let along = px(CUT_ALONG).min(h * 0.3);
    let soft = px(SOFT);
    // A short step along the cut from each of its ends, where a joint's curve meets it.
    let len = (f32::from(across).powi(2) + f32::from(along).powi(2))
        .sqrt()
        .max(1.);
    let (sx, sy) = (
        soft * (f32::from(across) / len),
        soft * (f32::from(along) / len),
    );
    let (right, bottom) = (x + w, y + h);
    let mut p = PathBuilder::fill();
    p.move_to(at(x, y));
    p.line_to(at(right - across - soft, y));
    p.curve_to(at(right - across + sx, y + sy), at(right - across, y));
    p.line_to(at(right - sx, y + along - sy));
    p.curve_to(at(right, y + along + soft), at(right, y + along));
    p.line_to(at(right, bottom - along - soft));
    p.curve_to(
        at(right - sx, bottom - along + sy),
        at(right, bottom - along),
    );
    p.line_to(at(right - across + sx, bottom - sy));
    p.curve_to(
        at(right - across - soft, bottom),
        at(right - across, bottom),
    );
    p.line_to(at(x, bottom));
    p.close();
    p.build().ok()
}
