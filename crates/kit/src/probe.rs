use gpui::{
    App, Bounds, BoxShadow, CursorStyle, Global, Hsla, IntoElement, ParentElement, Pixels,
    SharedString, Styled, canvas,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct Controls {
    pub drawn: BTreeMap<SharedString, Bounds<Pixels>>,
    pub over: BTreeSet<SharedString>,
    pub shown: BTreeSet<SharedString>,
    pub noted: BTreeMap<SharedString, Bounds<Pixels>>,
    pub texts: BTreeMap<SharedString, SharedString>,
    pub marks: Vec<(SharedString, Mark)>,
    pub band: Vec<Bar>,
    pub surfaces: Vec<Surface>,
    pub inks: BTreeMap<SharedString, Hsla>,
    pub buttons: BTreeMap<SharedString, Labels>,
    pub cursors: BTreeMap<SharedString, CursorStyle>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Labels {
    pub text: SharedString,
    pub label: SharedString,
    pub disabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Chosen,
    Keyboard,
    ChosenCursor,
    Hover,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub why: Why,
    pub ring: bool,
    pub color: Hsla,
    pub ground: Hsla,
    pub text: Option<Hsla>,
    pub shadow: Vec<BoxShadow>,
    pub border: bool,
    pub hover: Option<Hsla>,
    pub corners: [f32; 4],
    pub disabled: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    pub bounds: Bounds<Pixels>,
    pub corners: [f32; 4],
    pub color: Hsla,
}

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

    pub fn shows(cx: &App, name: &str) -> bool {
        cx.try_global::<Controls>()
            .is_some_and(|c| c.shown.contains(name))
    }
}

pub const ON: bool = cfg!(feature = "probes");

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

pub trait Probed: ParentElement + Sized {
    fn probe(self, name: impl Name) -> Self {
        if ON {
            self.child(probe(name.name()))
        } else {
            self
        }
    }

    fn texted(self, name: impl Name, text: SharedString) -> Self {
        if ON {
            self.child(texted(name.name(), text))
        } else {
            self
        }
    }

    fn inked(self, name: impl Name) -> Self {
        if ON {
            self.child(inked(name.name()))
        } else {
            self
        }
    }

    fn painted_note(self, name: impl FnOnce() -> Option<SharedString> + 'static) -> Self {
        if ON {
            self.child(painted_note(name))
        } else {
            self
        }
    }

    fn note(self, name: impl FnOnce() -> SharedString) -> Self {
        if ON { self.child(note(name())) } else { self }
    }

    fn popup(self, names: impl FnOnce() -> Vec<SharedString>) -> Self {
        if ON { self.child(popup(names())) } else { self }
    }

    fn marked(self, name: impl Name, mark: impl FnOnce() -> Mark) -> Self {
        if ON {
            self.child(marked(name.name(), mark()))
        } else {
            self
        }
    }

    fn labeled(self, name: impl Name, labels: impl FnOnce() -> Labels) -> Self {
        if ON {
            self.child(labeled(name.name(), labels()))
        } else {
            self
        }
    }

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

pub fn record(cx: &mut App, record: impl FnOnce(&mut Controls)) {
    if ON {
        record(cx.default_global::<Controls>());
    }
}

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

fn texted(name: SharedString, text: SharedString) -> impl IntoElement {
    canvas(
        move |b, _, cx| {
            let c = cx.default_global::<Controls>();
            c.drawn.insert(name.clone(), b);
            c.texts.insert(name, text);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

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

fn labeled(name: SharedString, labels: Labels) -> impl IntoElement {
    canvas(
        move |_, _, cx| {
            cx.default_global::<Controls>().buttons.insert(name, labels);
        },
        |_, _, _, _| {},
    )
    .absolute()
}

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
