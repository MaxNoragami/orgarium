//! Named controls and what was painted, for tests and checks: a person
//! finds a button by its name; so can a script, and a check can tell
//! whether it is inside the window and big enough to hit. Only a build
//! with the `probes` feature records anything; tests turn it on through
//! their dev-dependencies, and the app adds no element for it.
use gpui::{
    App, Bounds, BoxShadow, CursorStyle, Global, Hsla, IntoElement, ParentElement, Pixels,
    SharedString, Styled, canvas,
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
    /// Where each note's element was drawn, by name.
    pub noted: BTreeMap<SharedString, Bounds<Pixels>>,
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
    /// Each button's text, accessible label, and whether it is disabled, by name.
    pub buttons: BTreeMap<SharedString, Labels>,
    /// The pointer's shape each item set, by name, from [`crate::look::set_pointer`].
    pub cursors: BTreeMap<SharedString, CursorStyle>,
}

/// What a button shows and says: its text, its accessible label, and whether it is disabled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Labels {
    pub text: SharedString,
    pub label: SharedString,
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
        if !ON {
            return;
        }
        let c = cx.default_global::<Controls>();
        c.drawn.clear();
        c.over.clear();
        c.shown.clear();
        c.noted.clear();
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

/// Whether this build records what is painted: only with the `probes` feature, which tests turn on.
pub const ON: bool = cfg!(feature = "probes");

/// A record's name, made only when a record is made: a fixed name, an element's own id, or a closure that makes one.
pub trait Name {
    fn name(self) -> SharedString;
}

impl Name for &'static str {
    fn name(self) -> SharedString {
        self.into()
    }
}

impl Name for SharedString {
    fn name(self) -> SharedString {
        self
    }
}

impl<F: FnOnce() -> SharedString> Name for F {
    fn name(self) -> SharedString {
        self()
    }
}

/// Children that record what is painted. Without the `probes` feature each returns the element as it was, so the app gets no extra element; what to record is made only when it is recorded.
pub trait Probed: ParentElement + Sized {
    /// Record this element's bounds and the text color it hands down, under `name`.
    fn probe(self, name: impl Name) -> Self {
        if ON {
            self.child(probe(name.name()))
        } else {
            self
        }
    }

    /// Record the text color this element hands down to its text, under `name`.
    fn inked(self, name: impl Name) -> Self {
        if ON {
            self.child(inked(name.name()))
        } else {
            self
        }
    }

    /// Record, when this element is painted, the note `name` makes then: for text read from its layout as painted.
    fn painted_note(self, name: impl FnOnce() -> Option<SharedString> + 'static) -> Self {
        if ON {
            self.child(painted_note(name))
        } else {
            self
        }
    }

    /// Record `name` as shown, with this element's bounds, for a note that is not a control.
    fn note(self, name: impl FnOnce() -> SharedString) -> Self {
        if ON { self.child(note(name())) } else { self }
    }

    /// Record the controls `names` in this popover as drawn over the others.
    fn popup(self, names: impl FnOnce() -> Vec<SharedString>) -> Self {
        if ON { self.child(popup(names())) } else { self }
    }

    /// Record the mark on the item `name` when it is painted.
    fn marked(self, name: impl Name, mark: impl FnOnce() -> Mark) -> Self {
        if ON {
            self.child(marked(name.name(), mark()))
        } else {
            self
        }
    }

    /// Record what the button `name` shows and says when it is drawn.
    fn labeled(self, name: impl Name, labels: impl FnOnce() -> Labels) -> Self {
        if ON {
            self.child(labeled(name.name(), labels()))
        } else {
            self
        }
    }

    /// Record this element as a raised surface, from its style as it is now: call it after the last style is set.
    fn surfaced(mut self) -> Self
    where
        Self: Styled,
    {
        if !ON {
            return self;
        }
        let surface = crate::look::surface(&mut self);
        self.child(surfaced(surface))
    }
}

impl<E: ParentElement + Sized> Probed for E {}

/// Run `record` on the controls drawn, in a build that records.
pub fn record(cx: &mut App, record: impl FnOnce(&mut Controls)) {
    if ON {
        record(cx.default_global::<Controls>());
    }
}

/// A child of a popover that records the controls `names` in it as
/// drawn over the others.
fn popup(names: Vec<SharedString>) -> impl IntoElement {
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
fn probe(name: impl Into<SharedString>) -> impl IntoElement {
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
fn note(name: impl Into<SharedString>) -> impl IntoElement {
    let name = name.into();
    canvas(
        move |b, window, cx| {
            let ink = window.text_style().color;
            let c = cx.default_global::<Controls>();
            c.shown.insert(name.clone());
            c.noted.insert(name.clone(), b);
            c.inks.insert(name, ink);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// A child that records `mark` on the item `name` when the item is painted: an item laid out but not painted records nothing.
fn marked(name: SharedString, mark: Mark) -> impl IntoElement {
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
fn surfaced(surface: Surface) -> impl IntoElement {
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
fn labeled(name: SharedString, labels: Labels) -> impl IntoElement {
    canvas(
        move |_, _, cx| {
            cx.default_global::<Controls>().buttons.insert(name, labels);
        },
        |_, _, _, _| {},
    )
    .absolute()
}

/// A child that records the text color its parent hands down, under `name`.
fn inked(name: SharedString) -> impl IntoElement {
    canvas(
        move |_, window, cx| {
            let ink = window.text_style().color;
            cx.default_global::<Controls>().inks.insert(name, ink);
        },
        |_, _, _, _| {},
    )
    .absolute()
}

/// A child that records, when it is painted after its siblings, the note `name` makes then.
fn painted_note(name: impl FnOnce() -> Option<SharedString> + 'static) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, _, _, cx| {
            if let Some(name) = name() {
                cx.default_global::<Controls>().shown.insert(name);
            }
        },
    )
    .absolute()
}
