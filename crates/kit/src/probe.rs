//! Named controls and where they were drawn, for tests and checks:
//! a person finds a button by its name; so can a script, and a check can
//! tell whether it is inside the window and big enough to hit.
use gpui::{App, Bounds, Global, IntoElement, Pixels, SharedString, Styled, canvas};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct Controls {
    pub drawn: BTreeMap<SharedString, Bounds<Pixels>>,
    /// Controls in a popover over the others, such as an open dropdown's
    /// choices: they may cover what is under them.
    pub over: BTreeSet<SharedString>,
    /// Notes drawn for the eye only, such as a tooltip: no hit targets.
    pub shown: BTreeSet<SharedString>,
    /// The text each button showed, by name.
    pub texts: BTreeMap<SharedString, SharedString>,
}

impl Global for Controls {}

impl Controls {
    /// Forget the last frame's controls; call before drawing a new one.
    pub fn clear(cx: &mut App) {
        let c = cx.default_global::<Controls>();
        c.drawn.clear();
        c.over.clear();
        c.shown.clear();
        c.texts.clear();
    }

    pub fn get(cx: &App, name: &str) -> Option<Bounds<Pixels>> {
        cx.try_global::<Controls>()?.drawn.get(name).copied()
    }

    /// Was the note `name` shown in the last frame?
    pub fn shows(cx: &App, name: &str) -> bool {
        cx.try_global::<Controls>()
            .is_some_and(|c| c.shown.contains(name))
    }
}

/// A child of a popover that records the controls `names` in it as
/// drawn over the others.
pub fn popup(names: Vec<SharedString>) -> impl IntoElement {
    canvas(
        move |_, _, cx| cx.default_global::<Controls>().over.extend(names),
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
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

/// A child that records `name` as shown, for a note that is not a control.
pub fn note(name: impl Into<SharedString>) -> impl IntoElement {
    let name = name.into();
    canvas(
        move |_, _, cx| {
            cx.default_global::<Controls>().shown.insert(name);
        },
        |_, _, _, _| {},
    )
}
