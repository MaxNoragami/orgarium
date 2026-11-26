//! Pickers for Folio: a calendar derived from GPUI Kit 0.6.6 (Longbridge,
//! Apache-2.0, see NOTICE) and a clock-face time picker.
pub mod calendar;
pub mod clock;
pub mod probe;

pub use probe::{Controls, probe};

use gpui::{App, Hsla, KeyBinding, actions};

/// Colors and face the pickers draw with, given by the app.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub ink: Hsla,
    pub muted: Hsla,
    pub faint: Hsla,
    pub accent: Hsla,
    /// Text on the accent color.
    pub on_accent: Hsla,
    /// Hovered items and the dial's face.
    pub hover: Hsla,
    /// Days between the ends of a range.
    pub range: Hsla,
    pub font: &'static str,
}

/// Transitions between a picker's views. Off by default: a view
/// changes in one frame, with nothing to flicker; an app may turn them on.
#[derive(Clone, Copy, Debug, Default)]
pub struct Motion {
    /// Cross-fade when the dial changes between hours and minutes.
    pub step: Option<std::time::Duration>,
}

actions!(
    folio_kit,
    [Left, Right, Up, Down, PageUp, PageDown, Home, End, Pick]
);

/// Key context of a focused calendar or clock.
pub const CONTEXT: &str = "FolioKit";

pub fn bind_keys(cx: &mut App) {
    let ctx = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("left", Left, ctx),
        KeyBinding::new("right", Right, ctx),
        KeyBinding::new("up", Up, ctx),
        KeyBinding::new("down", Down, ctx),
        KeyBinding::new("pageup", PageUp, ctx),
        KeyBinding::new("pagedown", PageDown, ctx),
        KeyBinding::new("home", Home, ctx),
        KeyBinding::new("end", End, ctx),
        KeyBinding::new("enter", Pick, ctx),
        KeyBinding::new("space", Pick, ctx),
    ]);
}
