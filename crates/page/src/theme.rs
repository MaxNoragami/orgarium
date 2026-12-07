//! The colours a window is drawn in. Home and a note in no notebook take the warm theme: sienna on warm paper. A
//! notebook's window takes its notebook's hue: paper, chips, and edges tinted with it, and an accent of it deep enough
//! to read. Each window sets its theme as it starts to draw, and every colour in `style` reads the theme set, so two
//! windows on two notebooks each draw in their own.
use gpui::{Hsla, hsla, rgb};
use std::cell::Cell;

/// The least contrast text keeps on the paper and on a chip.
const READS: f32 = 4.5;
/// How far the meanings' hues turn toward a notebook's: all by one turn, the one that takes red half the way toward
/// the notebook's hue but never more than 15°, as Material harmonizes its colours with a source. Turned together,
/// they keep the warm theme's spacing, so no two meanings meet, red still means open, and green done.
const PULL: f32 = 0.5;
const MOST: f32 = 15. / 360.;

/// The warm theme's hues for what chips and text mean.
const TODO: f32 = 0.02;
const OPEN: f32 = 0.11;
const DONE: f32 = 0.36;
const PRIORITY: [f32; 3] = [0.0, 0.08, 0.14];
const OVERDUE: f32 = 0.0;
const TODAY: f32 = 0.09;

/// How a hue becomes a chip: the saturation and lightness of its text, and of its fill. A light theme draws deep
/// text on a pale fill; a dark one would draw the opposite.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    pub text: (f32, f32),
    pub fill: (f32, f32),
}

impl Tone {
    /// The chip of `hue`: text and fill, the text deepened where a hue needs it to read on the fill.
    pub fn of(self, hue: f32) -> (Hsla, Hsla) {
        let (ts, tl) = self.text;
        let (fs, fl) = self.fill;
        let fill = hsla(hue, fs, fl, 1.);
        (text_in(hue, ts, tl, fill), fill)
    }
}

/// The light themes' chips.
const LIGHT: Tone = Tone {
    text: (0.55, 0.3),
    fill: (0.6, 0.93),
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    /// Its hue: the notebook's tab is a chip of it.
    pub hue: f32,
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
    /// How a hue becomes a chip, for what chips mean and for notebooks' tabs.
    pub tone: Tone,
    /// The hues of what chips mean, as a terminal theme gives its own red and green: a TODO, another open state, a
    /// done one; priorities A, B, and C; a date overdue and a date today.
    pub todo: f32,
    pub open: f32,
    pub done: f32,
    pub priority: [f32; 3],
    pub overdue: f32,
    pub today: f32,
    /// Quiet warnings, and errors: text that reads on the paper.
    pub warn: Hsla,
    pub error: Hsla,
}

impl Theme {
    /// Warm sienna on warm paper: it sits with the paper and the serif rather than against them.
    pub fn warm() -> Self {
        Theme {
            hue: 0.045,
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
            chosen: LIGHT.of(0.045),
            tone: LIGHT,
            todo: TODO,
            open: OPEN,
            done: DONE,
            priority: PRIORITY,
            overdue: OVERDUE,
            today: TODAY,
            warn: rgb(0x8a590f).into(),
            error: rgb(0xb3261e).into(),
        }
    }

    /// A notebook's theme, from its `hue`: the warm theme's lightness for each colour, in that hue, with the muted
    /// text and the accent darkened until they read on the paper and on a chip. The paper is a faint pastel, very
    /// light but saturated, as a whiteboard's canvas colours are, so the notebook shows without weighing on the text.
    pub fn of_hue(hue: f32) -> Self {
        let tone = |s: f32, l: f32| hsla(hue, s, l, 1.);
        let by = turn(TODO, hue);
        let turned = |meaning: f32| (meaning + by).rem_euclid(1.);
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
            hue,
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
            chosen: LIGHT.of(hue),
            tone: LIGHT,
            todo: turned(TODO),
            open: turned(OPEN),
            done: turned(DONE),
            priority: PRIORITY.map(turned),
            overdue: turned(OVERDUE),
            today: turned(TODAY),
            warn: text_in(turned(OPEN), 0.8, 0.32, paper),
            error: text_in(turned(OVERDUE), 0.7, 0.42, paper),
        }
    }
}

impl Theme {
    /// A notebook's tab: a chip of the theme's hue.
    pub fn tab(&self) -> (Hsla, Hsla) {
        self.tone.of(self.hue)
    }
}

/// The built-in themes besides the warm one: one for each of 12 hues, by name.
pub const HUES: [(&str, f32); 12] = [
    ("red", 0.0),
    ("orange", 0.07),
    ("amber", 0.11),
    ("yellow", 0.15),
    ("lime", 0.22),
    ("green", 0.36),
    ("teal", 0.47),
    ("cyan", 0.53),
    ("blue", 0.6),
    ("indigo", 0.67),
    ("violet", 0.76),
    ("pink", 0.9),
];

/// The names `theme = "…"` takes in `config.toml`: the warm theme, then the 12 hues.
pub fn names() -> Vec<&'static str> {
    std::iter::once("warm")
        .chain(HUES.iter().map(|(name, _)| *name))
        .collect()
}

/// The built-in theme `name` names, in any case; None if it names none.
pub fn named(name: &str) -> Option<Theme> {
    if name.eq_ignore_ascii_case("warm") {
        return Some(Theme::warm());
    }
    let (_, hue) = HUES.iter().find(|(n, _)| n.eq_ignore_ascii_case(name))?;
    Some(Theme::of_hue(*hue))
}

/// The theme of a notebook that names none: one of the 12 hues, picked by its folder's name with FNV-1a, a fixed
/// hash, so a repository takes the same theme wherever it is cloned.
pub fn for_folder(folder: &str) -> Theme {
    Theme::of_hue(HUES[(fnv1a(folder) % 12) as usize].1)
}

/// The 32-bit FNV-1a hash of `text`.
pub fn fnv1a(text: &str) -> u32 {
    text.bytes()
        .fold(0x811c_9dc5, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))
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

/// The turn that takes `hue` toward `to`, the shorter way round the wheel: half the way, and 15° at most.
pub fn turn(hue: f32, to: f32) -> f32 {
    let mut d = to - hue;
    if d > 0.5 {
        d -= 1.;
    } else if d < -0.5 {
        d += 1.;
    }
    (d * PULL).clamp(-MOST, MOST)
}

/// Text in `hue` at saturation `s`, from lightness `from` down until it reads on `ground`.
fn text_in(hue: f32, s: f32, from: f32, ground: Hsla) -> Hsla {
    let steps = (0..40).map(|n| from - n as f32 * 0.01);
    let l = steps
        .clone()
        .find(|l| contrast(hsla(hue, s, *l, 1.), ground) >= READS)
        .unwrap_or(0.2);
    hsla(hue, s, l, 1.)
}

/// The WCAG contrast of `a` on `b`.
fn contrast(a: Hsla, b: Hsla) -> f32 {
    ui_kit::look::contrast(a, b)
}
