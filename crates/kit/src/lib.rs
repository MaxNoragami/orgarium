//! Controls: a calendar derived from GPUI Kit 0.6.6 (Longbridge,
//! Apache-2.0, see NOTICE), a clock-face time picker, and buttons,
//! segmented controls, dropdowns, menus and tooltips on GPUI Kit's
//! headless parts. Page code builds its controls from these.
pub mod button;
pub mod calendar;
pub mod clock;
pub mod dropdown;
pub mod icon;
pub mod menu;
pub mod probe;
pub mod segmented;
pub mod tooltip;

pub use button::Button;
pub use dropdown::{Dropdown, Item};
pub use icon::Icon;
pub use segmented::Segmented;

pub use probe::{Controls, probe};

use gpui::{
    App, Div, Hsla, InteractiveElement, KeyBinding, ParentElement, Role, SharedString, Stateful,
    StatefulInteractiveElement, actions, div,
};

/// A popover card, named `id` and read out as a dialog called `label`.
pub fn dialog(id: &'static str, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .child(probe(id))
        .role(Role::Dialog)
        .aria_label(label)
}

/// Colors and face the pickers draw with, given by the app.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub ink: Hsla,
    pub muted: Hsla,
    pub faint: Hsla,
    pub accent: Hsla,
    pub paper: Hsla,
    /// The border of a popover or a card: 3:1 against the paper.
    pub edge: Hsla,
    /// Text on the accent color.
    pub on_accent: Hsla,
    /// Hovered items and the dial's face.
    pub hover: Hsla,
    /// Days between the ends of a range.
    pub range: Hsla,
    /// A chosen thing, text and background: a soft pastel, as the chips.
    pub chosen: (Hsla, Hsla),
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
    ui_kit,
    [
        Left,
        Right,
        Up,
        Down,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        PageUp,
        PageDown,
        Home,
        End,
        Pick,
        Close
    ]
);

/// Key context of a focused calendar or clock.
pub const CONTEXT: &str = "Kit";

pub fn bind_keys(cx: &mut App) {
    let ctx = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("left", Left, ctx),
        KeyBinding::new("right", Right, ctx),
        KeyBinding::new("up", Up, ctx),
        KeyBinding::new("down", Down, ctx),
        KeyBinding::new("shift-left", SelectLeft, ctx),
        KeyBinding::new("shift-right", SelectRight, ctx),
        KeyBinding::new("shift-up", SelectUp, ctx),
        KeyBinding::new("shift-down", SelectDown, ctx),
        KeyBinding::new("pageup", PageUp, ctx),
        KeyBinding::new("pagedown", PageDown, ctx),
        KeyBinding::new("home", Home, ctx),
        KeyBinding::new("end", End, ctx),
        KeyBinding::new("enter", Pick, ctx),
        KeyBinding::new("space", Pick, ctx),
    ]);
    let list = Some(dropdown::LIST);
    cx.bind_keys([
        KeyBinding::new("up", Up, list),
        KeyBinding::new("down", Down, list),
        KeyBinding::new("enter", Pick, list),
        KeyBinding::new("space", Pick, list),
        KeyBinding::new("escape", Close, list),
        KeyBinding::new("down", Down, Some(dropdown::DROPDOWN)),
        KeyBinding::new("enter", gpui::NoAction, Some(button::BUTTON)),
        KeyBinding::new("space", gpui::NoAction, Some(button::BUTTON)),
        KeyBinding::new("left", Left, Some(segmented::SEGMENTS)),
        KeyBinding::new("right", Right, Some(segmented::SEGMENTS)),
    ]);
}
