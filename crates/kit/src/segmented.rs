//! A segmented control: a row of choices, one picked, on a shared track.
//! Its segments are radio buttons, or tabs for switching views. Tab
//! reaches the picked one; Left and Right pick the one beside it.
use crate::{Left, Palette, Right, button::Button};
use gpui::{
    App, ClickEvent, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

/// Key context of a focused segment.
pub const SEGMENTS: &str = "KitSegments";

#[derive(IntoElement)]
pub struct Segmented {
    id: SharedString,
    label: SharedString,
    palette: Palette,
    items: Vec<Button>,
    tabs: bool,
}

impl Segmented {
    /// A group named `id`, read out as `label`.
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        palette: Palette,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            palette,
            items: Vec::new(),
            tabs: false,
        }
    }

    /// Segments switch between views, as tabs.
    pub fn tabs(mut self) -> Self {
        self.tabs = true;
        self
    }

    /// A segment; `.on(true)` on the picked one.
    pub fn item(mut self, item: Button) -> Self {
        self.items.push(item);
        self
    }

    fn focus(&self, window: &mut Window, cx: &mut App) -> Vec<FocusHandle> {
        let state: Entity<Vec<FocusHandle>> =
            window.use_keyed_state(self.id.clone(), cx, |_, _| Vec::new());
        let n = self.items.len();
        state.update(cx, |handles, cx| {
            while handles.len() < n {
                handles.push(cx.focus_handle());
            }
            handles.truncate(n);
            handles.clone()
        })
    }
}

/// Pick the segment `by` away from the focused one and focus it.
fn step(
    handles: &[FocusHandle],
    picks: &[Option<crate::button::Handler>],
    by: isize,
    window: &mut Window,
    cx: &mut App,
) {
    let n = handles.len() as isize;
    let Some(at) = handles.iter().position(|h| h.is_focused(window)) else {
        return;
    };
    let to = (at as isize + by).clamp(0, n - 1) as usize;
    window.focus(&handles[to], cx);
    if let Some(f) = &picks[to] {
        f(&ClickEvent::default(), window, cx);
    }
}

impl RenderOnce for Segmented {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let handles = self.focus(window, cx);
        let picked = self.items.iter().position(|b| b.on).unwrap_or(0);
        let picks: Vec<_> = self.items.iter().map(|b| b.handler.clone()).collect();
        let role = if self.tabs {
            Role::Tab
        } else {
            Role::RadioButton
        };
        let items: Vec<Button> = self
            .items
            .into_iter()
            .zip(handles.iter().cloned())
            .enumerate()
            .map(|(i, (mut b, focus))| {
                b.role = role;
                b.tab_stop = i == picked;
                b.focus = Some(focus);
                b.ground = Some(self.palette.hover);
                b.grow()
            })
            .collect();
        let (h, p) = (handles.clone(), picks.clone());
        div()
            .id(self.id)
            .key_context(SEGMENTS)
            .role(if self.tabs {
                Role::TabList
            } else {
                Role::RadioGroup
            })
            .aria_label(self.label)
            .on_action(move |_: &Left, window, cx| step(&h, &p, -1, window, cx))
            .on_action(move |_: &Right, window, cx| step(&handles, &picks, 1, window, cx))
            .flex_1()
            .flex()
            .gap(px(2.))
            .p(px(2.))
            .rounded(px(8.))
            .bg(self.palette.hover)
            .children(items)
    }
}
