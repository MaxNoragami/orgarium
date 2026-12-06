//! The colours a window is drawn in. Home and a note in no notebook take the warm theme: sienna on warm paper. A
//! notebook's window takes its notebook's hue: paper, chips, and edges tinted with it, and an accent of it deep enough
//! to read. Each window sets its theme as it starts to draw, and every colour in `style` reads the theme set, so two
//! windows on two notebooks each draw in their own.
use gpui::{Hsla, hsla, rgb};
use std::cell::Cell;

/// The least contrast text keeps on the paper and on a chip.
const READS: f32 = 4.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub ink: Hsla,
    pub muted: Hsla,
    pub faint: Hsla,
    /// The quiet 1 px edge of a popover or card at rest.
    pub edge: Hsla,
    pub paper: Hsla,
    /// Links, dates, and picked choices.
    pub accent: Hsla,
    /// Behind chips and controls under the pointer.
    pub chip: Hsla,
    /// Behind code: a shade off the paper.
    pub code_bg: Hsla,
    /// The tint of a quote's card, laid over what is below it.
    pub quote_bg: Hsla,
    pub selection: Hsla,
    /// A chosen option in a control: text and fill.
    pub chosen: (Hsla, Hsla),
}

impl Theme {
    /// Warm sienna on warm paper: it sits with the paper and the serif rather than against them.
    pub fn warm() -> Self {
        Theme {
            ink: rgb(0x1d1c1a).into(),
            muted: rgb(0x696662).into(),
            faint: rgb(0xc9c5bd).into(),
            edge: rgb(0xe3dfd7).into(),
            paper: rgb(0xfdfcfa).into(),
            accent: rgb(0x9b4a2c).into(),
            chip: rgb(0xefece6).into(),
            code_bg: rgb(0xf3f0ea).into(),
            quote_bg: hsla(0.09, 0.5, 0.45, 0.075),
            selection: hsla(0.08, 0.7, 0.55, 0.22),
            chosen: crate::chips::tint(0.045),
        }
    }

    /// A notebook's theme, from its `hue`: the warm theme's lightness for each colour, in that hue, with the muted
    /// text and the accent darkened until they read on the paper and on a chip. The paper is a faint pastel, very
    /// light but saturated, as a whiteboard's canvas colours are, so the notebook shows without weighing on the text.
    pub fn of_hue(hue: f32) -> Self {
        let tone = |s: f32, l: f32| hsla(hue, s, l, 1.);
        let (paper, chip) = (tone(0.8, 0.978), tone(0.4, 0.925));
        let reads = |s: f32, from: f32| {
            let steps = (0..40).map(|n| from - n as f32 * 0.01);
            let ok = |l: &f32| {
                [paper, chip]
                    .iter()
                    .all(|bg| contrast(tone(s, *l), *bg) >= READS)
            };
            tone(s, steps.clone().find(ok).unwrap_or(0.2))
        };
        Theme {
            ink: tone(0.1, 0.11),
            muted: reads(0.06, 0.42),
            faint: tone(0.12, 0.76),
            edge: tone(0.25, 0.87),
            paper,
            accent: reads(0.55, 0.4),
            chip,
            code_bg: tone(0.35, 0.945),
            quote_bg: hsla(hue, 0.5, 0.45, 0.075),
            selection: hsla(hue, 0.7, 0.55, 0.22),
            chosen: crate::chips::tint(hue),
        }
    }
}

thread_local! {
    static CURRENT: Cell<Theme> = Cell::new(Theme::warm());
}

/// Draw in `theme` from now on, on this thread: a window sets it as it starts to draw.
pub fn set(theme: Theme) {
    CURRENT.with(|c| c.set(theme));
}

/// The theme being drawn in.
pub fn current() -> Theme {
    CURRENT.with(Cell::get)
}

/// The WCAG contrast of `a` on `b`.
fn contrast(a: Hsla, b: Hsla) -> f32 {
    ui_kit::look::contrast(a, b)
}
