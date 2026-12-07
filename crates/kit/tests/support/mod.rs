//! Shared by the kit's tests: a palette, and helpers to find, click, and press what a window drew.
#![allow(dead_code)]
use gpui::{
    Bounds, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, Pixels, VisualTestContext, hsla,
};
use ui_kit::{Controls, Palette};

pub fn palette() -> Palette {
    let grey = hsla(0., 0., 0.5, 1.);
    Palette {
        ink: hsla(0., 0., 0.1, 1.),
        muted: grey,
        faint: grey,
        accent: hsla(0.05, 0.6, 0.4, 1.),
        paper: hsla(0., 0., 1., 1.),
        edge: hsla(0., 0., 0.9, 1.),
        ring: hsla(0.05, 0.6, 0.4, 1.),
        on_accent: hsla(0., 0., 1., 1.),
        hover: hsla(0., 0., 0.94, 1.),
        range: grey,
        chosen: (hsla(0.05, 0.55, 0.32, 1.), hsla(0.05, 0.6, 0.93, 1.)),
        font: "Noto Sans",
    }
}

/// Where `name` was drawn in the last frame.
pub fn bounds(cx: &mut VisualTestContext, name: &str) -> Option<Bounds<Pixels>> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|_, cx| Controls::get(cx, name))
}

pub fn drawn(cx: &mut VisualTestContext, name: &str) -> bool {
    bounds(cx, name).is_some()
}

pub fn click(cx: &mut VisualTestContext, name: &str) {
    let at = bounds(cx, name).unwrap_or_else(|| panic!("{name} is not drawn"));
    cx.simulate_click(at.center(), Modifiers::none());
    cx.run_until_parked();
}

/// Press and release `key`: a focused button acts when the key comes up.
pub fn press(cx: &mut VisualTestContext, key: &str) {
    let keystroke = Keystroke::parse(key).unwrap();
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
}
