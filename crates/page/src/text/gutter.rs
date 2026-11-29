//! The marker in a block's margin, drawn from its bullet widget: a
//! heading's glyph, a list item's bullet, number or checkbox. A revealed
//! bullet shows as its text instead, so the margin is empty.
use crate::layout::Gutter;
use crate::markers::Marker;
use crate::shape::BULLET_COLUMN;
use crate::style::{self, BlockStyle};
use gpui::{Font, Pixels, ShapedLine, TextRun, Window, font, point, px};
use org_text::{Bullet, Piece, Shown, Widget};

/// Space between a list item's marker and its text.
const ITEM_GAP: f32 = 14.;
/// Space between an ordered item's number and its text.
const NUMBER_GAP: f32 = 6.;

/// The margin marker of what `shown` shows, if its bullet is closed.
pub(super) fn gutter(
    shown: &Shown,
    style: &BlockStyle,
    middle: Pixels,
    window: &Window,
) -> Option<Gutter> {
    let bullet = shown.pieces.iter().find_map(|p| match p {
        Piece::Widget {
            widget: Widget::Bullet(b),
            ..
        } => Some(b),
        _ => None,
    })?;
    let item = style.indent - px(ITEM_GAP);
    let (marker, size, center) = match bullet {
        Bullet::Heading(level) => {
            let size = px(14. - ((*level).min(4) as f32 - 1.));
            let x = style.indent - px(BULLET_COLUMN);
            (Marker::Heading(*level), size, point(x, middle))
        }
        Bullet::Item(depth) => (Marker::Bullet(*depth), px(11.), point(item, middle)),
        Bullet::Check(c) => (Marker::Check(*c), px(13.), point(item, middle)),
        Bullet::Number(n) => {
            let x = style.indent - px(NUMBER_GAP);
            let label = Box::new(number(n, style, window));
            (
                Marker::Number(label),
                px(0.),
                point(x, style.line_height / 2.),
            )
        }
    };
    Some(Gutter {
        marker,
        center,
        size,
        checkbox: matches!(bullet, Bullet::Check(_)),
    })
}

/// An ordered item's counter, in its text's face, muted.
fn number(n: &str, style: &BlockStyle, window: &Window) -> ShapedLine {
    let run = TextRun {
        len: n.len(),
        font: Font {
            weight: style.weight,
            ..font(style.family)
        },
        color: style::muted(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let text = n.to_owned().into();
    window
        .text_system()
        .shape_line(text, style.size, &[run], None)
}
