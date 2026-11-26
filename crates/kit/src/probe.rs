//! Named controls and where they were drawn, for playbooks and checks:
//! a person finds a button by its name; so can a script, and a check can
//! tell whether it is inside the window and big enough to hit.
use gpui::{App, Bounds, Global, IntoElement, Pixels, SharedString, Styled, canvas};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Controls {
    pub drawn: BTreeMap<SharedString, Bounds<Pixels>>,
}

impl Global for Controls {}

impl Controls {
    /// Forget the last frame's controls; call before drawing a new one.
    pub fn clear(cx: &mut App) {
        cx.default_global::<Controls>().drawn.clear();
    }

    pub fn get(cx: &App, name: &str) -> Option<Bounds<Pixels>> {
        cx.try_global::<Controls>()?.drawn.get(name).copied()
    }
}

/// A child that records its parent's bounds under `name` when drawn.
pub fn probe(name: impl Into<SharedString>) -> impl IntoElement {
    let name = name.into();
    canvas(
        move |b, _, cx| {
            cx.default_global::<Controls>().drawn.insert(name, b);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}
