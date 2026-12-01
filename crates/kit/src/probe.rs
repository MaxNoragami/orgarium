//! Named controls and where they were drawn, for tests and checks:
//! a person finds a button by its name; so can a script, and a check can
//! tell whether it is inside the window and big enough to hit.
use gpui::{
    App, Bounds, BoxShadow, CursorStyle, Global, Hsla, IntoElement, Pixels, SharedString, Styled,
    canvas,
};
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
    /// The marks drawn on items, in drawing order, with the item's name.
    pub marks: Vec<(SharedString, Mark)>,
    /// The bars of a calendar's band, as painted.
    pub band: Vec<Bar>,
    /// The pointer's shape over each item that sets one, by name.
    pub cursors: BTreeMap<SharedString, CursorStyle>,
}

/// Why an item shows a mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The item is the chosen one in its group.
    Chosen,
    /// The keyboard is on it: keyboard focus, a list's row, or the calendar's cursor.
    Keyboard,
    /// The keyboard is on the chosen item: the chosen fill one step darker.
    ChosenCursor,
    /// The pointer is over it.
    Hover,
}

/// A mark as painted: a fill or a ring of `color` on `ground`, the text on it, its shadow and whether it has a border.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub why: Why,
    pub ring: bool,
    pub color: Hsla,
    pub ground: Hsla,
    pub text: Option<Hsla>,
    pub shadow: Vec<BoxShadow>,
    pub border: bool,
    /// The fill the item takes under the pointer, if it changes there.
    pub hover: Option<Hsla>,
    /// The radii of its corners in pixels: top left, top right, bottom right, bottom left.
    pub corners: [f32; 4],
    /// The item is not pickable now, and its mark shows faded.
    pub disabled: bool,
}

/// A quad painted for a calendar's band: where, its corners as in [`Mark`], and its color.
#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    pub bounds: Bounds<Pixels>,
    pub corners: [f32; 4],
    pub color: Hsla,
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
        c.marks.clear();
        c.band.clear();
        c.cursors.clear();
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

/// A child that records `mark` on the item `name` when the item is painted: an item laid out but not painted records nothing.
pub fn mark(name: impl Into<SharedString>, mark: Mark) -> impl IntoElement {
    let name = name.into();
    canvas(
        |_, _, _| {},
        move |_, _, _, cx| cx.default_global::<Controls>().marks.push((name, mark)),
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// A child that records `style` as the pointer's shape over the item `name` when the item is drawn.
pub fn cursor(name: impl Into<SharedString>, style: CursorStyle) -> impl IntoElement {
    let name = name.into();
    canvas(
        move |_, _, cx| {
            cx.default_global::<Controls>().cursors.insert(name, style);
        },
        |_, _, _, _| {},
    )
}
