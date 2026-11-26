//! Chips: TODO state, priority, tags, planning dates, folded drawers.
use crate::style;
use gpui::{
    Bounds, FontWeight, Hsla, Pixels, ShapedLine, SharedString, TextRun, Window, hsla, point, px,
    size,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChipKind {
    Todo,
    Priority,
    Tags,
    /// Index of the item in the planning line.
    Planning(usize),
    /// Folded drawer or settings; clicking unfolds.
    Fold,
    /// Shown only, e.g. file tags.
    Label,
}

pub struct Chip {
    pub kind: ChipKind,
    pub label: ShapedLine,
    /// Relative to the block: x within the text column, y from its top.
    pub bounds: Bounds<Pixels>,
    pub fg: Hsla,
    pub bg: Hsla,
}

pub const HEIGHT: f32 = 21.;
const PAD: f32 = 7.;
pub const GAP: f32 = 6.;

impl Chip {
    pub fn new(
        window: &Window,
        text: impl Into<SharedString>,
        kind: ChipKind,
        (fg, bg): (Hsla, Hsla),
    ) -> Self {
        let text = text.into();
        let run = TextRun {
            len: text.len(),
            font: gpui::Font {
                weight: FontWeight::MEDIUM,
                ..gpui::font(style::SANS)
            },
            color: fg,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let label = window.text_system().shape_line(text, px(12.), &[run], None);
        let w = label.width + px(PAD * 2.);
        Self {
            kind,
            label,
            bounds: Bounds::new(point(px(0.), px(0.)), size(w, px(HEIGHT))),
            fg,
            bg,
        }
    }

    pub fn at(mut self, x: Pixels, y: Pixels) -> Self {
        self.bounds.origin = point(x, y);
        self
    }

    pub fn width(&self) -> Pixels {
        self.bounds.size.width
    }

    /// Where the label text starts, relative to the chip.
    pub fn text_offset() -> Pixels {
        px(PAD)
    }
}

fn tint(hue: f32) -> (Hsla, Hsla) {
    (hsla(hue, 0.55, 0.32, 1.), hsla(hue, 0.6, 0.93, 1.))
}

pub fn neutral() -> (Hsla, Hsla) {
    (style::muted(), style::chip())
}

/// Open states are warm, done states green or grey.
pub fn todo(keyword: &str, done: bool) -> (Hsla, Hsla) {
    match (done, keyword) {
        (true, "DONE") => tint(0.36),
        (true, _) => neutral(),
        (false, "TODO") => tint(0.02),
        (false, _) => tint(0.11),
    }
}

pub fn priority(p: char) -> (Hsla, Hsla) {
    match p {
        'A' => tint(0.0),
        'B' => tint(0.08),
        'C' => tint(0.14),
        _ => neutral(),
    }
}

pub fn overdue() -> (Hsla, Hsla) {
    tint(0.0)
}

pub fn due_today() -> (Hsla, Hsla) {
    tint(0.09)
}

pub fn date() -> (Hsla, Hsla) {
    (style::accent(), style::chip())
}
