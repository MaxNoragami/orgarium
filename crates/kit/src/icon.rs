//! Icons: SVG from Lucide (ISC, see icons/LICENSE-LUCIDE), bundled into
//! the binary and drawn in the color of the text around them.
use gpui::{Hsla, Styled, Svg, px, svg};

/// An icon the controls draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Check,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    ExternalLink,
    Minus,
    Pencil,
    Plus,
    Repeat,
    Square,
    Unlink,
    X,
}

impl Icon {
    pub const ALL: [Icon; 12] = [
        Icon::Check,
        Icon::ChevronDown,
        Icon::ChevronLeft,
        Icon::ChevronRight,
        Icon::ExternalLink,
        Icon::Minus,
        Icon::Pencil,
        Icon::Plus,
        Icon::Repeat,
        Icon::Square,
        Icon::Unlink,
        Icon::X,
    ];

    /// The SVG source.
    pub fn bytes(self) -> &'static [u8] {
        match self {
            Icon::Check => include_bytes!("../icons/check.svg"),
            Icon::ChevronDown => include_bytes!("../icons/chevron-down.svg"),
            Icon::ChevronLeft => include_bytes!("../icons/chevron-left.svg"),
            Icon::ChevronRight => include_bytes!("../icons/chevron-right.svg"),
            Icon::ExternalLink => include_bytes!("../icons/external-link.svg"),
            Icon::Minus => include_bytes!("../icons/minus.svg"),
            Icon::Pencil => include_bytes!("../icons/pencil.svg"),
            Icon::Plus => include_bytes!("../icons/plus.svg"),
            Icon::Repeat => include_bytes!("../icons/repeat.svg"),
            Icon::Square => include_bytes!("../icons/square.svg"),
            Icon::Unlink => include_bytes!("../icons/unlink.svg"),
            Icon::X => include_bytes!("../icons/x.svg"),
        }
    }

    /// The icon `size` px square, in `color`; an SVG takes no color from its parent.
    pub fn draw(self, size: f32, color: Hsla) -> Svg {
        svg()
            .data(self.bytes())
            .size(px(size))
            .flex_none()
            .text_color(color)
    }
}

/// Whether `text` uses a character as an icon: a lone mark such as `+`, or an arrow, shape or sign such as `▾`, `‹`, `×` or `↻`.
pub fn is_glyph(text: &str) -> bool {
    let t = text.trim();
    let mut chars = t.chars();
    let lone = matches!((chars.next(), chars.next()), (Some(c), None) if !c.is_alphanumeric());
    lone || t.starts_with("+ ") || has_symbol(t)
}

/// Whether `text` holds an arrow, shape or sign that only an icon should draw.
pub fn has_symbol(text: &str) -> bool {
    text.chars().any(symbol)
}

/// Arrows, math and technical signs, shapes, dingbats, single angle quotes, and `×`.
fn symbol(c: char) -> bool {
    matches!(
        c,
        '\u{2190}'..='\u{2BFF}' | '\u{2039}' | '\u{203A}' | '\u{00D7}'
    )
}
