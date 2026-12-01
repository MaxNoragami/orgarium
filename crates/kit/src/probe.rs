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
    /// The raised surfaces painted, in painting order.
    pub surfaces: Vec<Surface>,
    /// The text color each control and note drew its text in, by name, as GPUI hands it down to the text inside.
    pub inks: BTreeMap<SharedString, Hsla>,
    /// Each button's text, accessible label, tooltip, and whether it is disabled, by name.
    pub buttons: BTreeMap<SharedString, Labels>,
    /// The pointer's shape each item set, by name, from [`crate::look::set_pointer`].
    pub cursors: BTreeMap<SharedString, CursorStyle>,
}

/// What a button shows and says: its text, its accessible label, its tooltip, and whether it is disabled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Labels {
    pub text: SharedString,
    pub label: SharedString,
    pub about: Option<SharedString>,
    pub disabled: bool,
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

/// A raised surface as painted, such as a popover, a menu, a list, or a tooltip: where, its fill, the width of its edge on each side (top, right, bottom, left), its edge's color, its corners as in [`Mark`], and its shadow.
#[derive(Clone, Debug, PartialEq)]
pub struct Surface {
    pub bounds: Bounds<Pixels>,
    pub fill: Option<Hsla>,
    pub edge: Option<Hsla>,
    pub widths: [f32; 4],
    pub corners: [f32; 4],
    pub shadow: Vec<BoxShadow>,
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
        c.surfaces.clear();
        c.inks.clear();
        c.buttons.clear();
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
        move |b, window, cx| {
            let ink = window.text_style().color;
            let c = cx.default_global::<Controls>();
            c.drawn.insert(name.clone(), b);
            c.inks.insert(name, ink);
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
        move |_, window, cx| {
            let ink = window.text_style().color;
            let c = cx.default_global::<Controls>();
            c.shown.insert(name.clone());
            c.inks.insert(name, ink);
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

/// A child that records `surface`, its parent's look, with the parent's bounds when it is painted.
pub fn surface(surface: Surface) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, _, cx| {
            let painted = Surface { bounds, ..surface };
            cx.default_global::<Controls>().surfaces.push(painted)
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// A child that records what the button `name` shows and says when it is drawn.
pub fn labels(name: SharedString, labels: Labels) -> impl IntoElement {
    canvas(
        move |_, _, cx| {
            cx.default_global::<Controls>().buttons.insert(name, labels);
        },
        |_, _, _, _| {},
    )
    .absolute()
}
