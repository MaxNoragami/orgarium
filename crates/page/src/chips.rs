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
    /// The `n`th tag.
    Tags(usize),
    /// Index of the item in the planning line.
    Planning(usize),
    /// Folded drawer or settings; clicking unfolds.
    Fold,
    /// Shown only, e.g. file tags.
    Label,
    /// A code block's language: opens its `#+begin_src` line.
    Lang,
}

pub struct Chip {
    pub kind: ChipKind,
    pub label: ShapedLine,
    /// The label in the deeper colour it takes on a selected chip.
    marked: ShapedLine,
    /// A second, inverted part, as org-modern draws a date's time: the
    /// chip's colour as background, the paper as text.
    pub tail: Option<ShapedLine>,
    /// Relative to the block: x within the text column, y from its top.
    pub bounds: Bounds<Pixels>,
    pub fg: Hsla,
    pub bg: Hsla,
    /// The Org text it stands for, in the note.
    pub source: Option<std::ops::Range<usize>>,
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
        let label = shape(window, text.clone(), fg, FontWeight::MEDIUM);
        let marked = shape(window, text, selected_fg(fg), FontWeight::MEDIUM);
        let w = label.width + px(PAD * 2.);
        Self {
            kind,
            label,
            marked,
            tail: None,
            bounds: Bounds::new(point(px(0.), px(0.)), size(w, px(HEIGHT))),
            fg,
            bg,
            source: None,
        }
    }

    /// The chip stands for `source` in the note.
    pub fn of(mut self, source: std::ops::Range<usize>) -> Self {
        self.source = Some(source);
        self
    }

    /// Does the selection `sel` take in some of what the chip stands for?
    pub fn selected(&self, sel: &std::ops::Range<usize>) -> bool {
        self.source
            .as_ref()
            .is_some_and(|s| sel.start < s.end && s.start < sel.end)
    }

    /// Add the inverted second part, unless `text` is empty.
    pub fn with_tail(mut self, window: &Window, text: impl Into<SharedString>) -> Self {
        let text = text.into();
        if text.is_empty() {
            return self;
        }
        let tail = shape(window, text, style::paper(), FontWeight::SEMIBOLD);
        self.bounds.size.width += tail.width + px(PAD * 2.);
        self.tail = Some(tail);
        self
    }

    /// Where the tail starts, relative to the chip.
    pub fn tail_offset(&self) -> Pixels {
        self.label.width + px(PAD * 2.)
    }

    /// Its text and background colours as drawn, selected or not.
    pub fn colors(&self, selected: bool) -> (Hsla, Hsla) {
        match selected {
            true => (selected_fg(self.fg), selected_bg(self.bg)),
            false => (self.fg, self.bg),
        }
    }

    /// Paint at `bounds` (in window coordinates), with the selection's
    /// tint if `selected`; returns the colours drawn.
    pub fn paint(
        &self,
        bounds: Bounds<Pixels>,
        selected: bool,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> (Hsla, Hsla) {
        use gpui::{TextAlign, fill};
        let r = px(5.);
        let (fg, bg) = self.colors(selected);
        window.paint_quad(fill(bounds, bg).corner_radii(r));
        let h = bounds.size.height;
        let text = bounds.origin + point(px(PAD), px(0.));
        let label = if selected { &self.marked } else { &self.label };
        let _ = label.paint(text, h, TextAlign::Left, None, window, cx);
        if let Some(tail) = &self.tail {
            let x = self.tail_offset();
            let part = Bounds::new(
                bounds.origin + point(x, px(0.)),
                size(bounds.size.width - x, h),
            );
            let corners = gpui::Corners {
                top_left: px(0.),
                bottom_left: px(0.),
                top_right: r,
                bottom_right: r,
            };
            window.paint_quad(fill(part, fg).corner_radii(corners));
            let at = part.origin + point(px(PAD), px(0.));
            let _ = tail.paint(at, h, TextAlign::Left, None, window, cx);
        }
        (fg, bg)
    }

    pub fn at(mut self, x: Pixels, y: Pixels) -> Self {
        self.bounds.origin = point(x, y);
        self
    }

    pub fn width(&self) -> Pixels {
        self.bounds.size.width
    }
}

fn shape(window: &Window, text: SharedString, color: Hsla, weight: FontWeight) -> ShapedLine {
    let run = TextRun {
        len: text.len(),
        font: gpui::Font {
            weight,
            ..gpui::font(style::SANS)
        },
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window.text_system().shape_line(text, px(12.), &[run], None)
}

/// A chip's text colour on a selected chip: deep enough to read on the
/// selection's tint.
pub fn selected_fg(fg: Hsla) -> Hsla {
    hsla(fg.h, fg.s, fg.l.min(0.25), fg.a)
}

/// A chip's background with the selection's tint laid over it.
pub fn selected_bg(bg: Hsla) -> Hsla {
    let (f, b) = (gpui::Rgba::from(style::selection()), gpui::Rgba::from(bg));
    let mix = |x: f32, y: f32| x * f.a + y * (1. - f.a);
    gpui::Rgba {
        r: mix(f.r, b.r),
        g: mix(f.g, b.g),
        b: mix(f.b, b.b),
        a: 1.,
    }
    .into()
}

fn tint(hue: f32) -> (Hsla, Hsla) {
    (hsla(hue, 0.55, 0.3, 1.), hsla(hue, 0.6, 0.93, 1.))
}

/// A setting's key: muted text, no box.
pub fn setting() -> (Hsla, Hsla) {
    (style::muted(), style::paper())
}

/// The space before a chip's text; a label without a box lines up with
/// the text column by shifting left by it.
pub fn text_pad() -> f32 {
    PAD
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

/// A chosen option in a control: the accent's hue, as a pastel.
pub fn chosen() -> (Hsla, Hsla) {
    tint(0.045)
}

pub fn date() -> (Hsla, Hsla) {
    (style::accent(), style::chip())
}
