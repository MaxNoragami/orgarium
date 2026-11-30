//! Where text sits among quote cards, and where each card is drawn around it: one rule for both, so text never leaves its card.
use super::layout::QUOTE_INDENT;
use crate::style::{QUOTE_MIN, QUOTE_RIGHT};
use gpui::{Pixels, px};

/// How far right of the column's edge the outermost card reaches, as a code card does.
const CARD_BLEED: f32 = 10.;
/// The room a row keeps clear at its right.
const ROW_END: f32 = 8.;

/// How many cards a block's text is set inside, of the `depth` around it, starting from `x` in a column `width` wide: as many as leave the text at least [`QUOTE_MIN`] wide. Deeper cards are drawn on the deepest of those.
pub fn drawn_depth(depth: usize, x: Pixels, width: Pixels) -> usize {
    (0..=depth)
        .rev()
        .find(|&d| text_width(d, x, width) >= px(QUOTE_MIN))
        .unwrap_or(0)
}

/// How wide text inside `depth` cards is, from `x` in a column `width` wide.
fn text_width(depth: usize, x: Pixels, width: Pixels) -> Pixels {
    width - px(ROW_END) - right_inset(depth) - x - px(QUOTE_INDENT * depth as f32)
}

/// How far in from the column's edge text inside `depth` cards ends, before the row's own room: each card inside another is [`QUOTE_RIGHT`] in from it.
pub fn right_inset(depth: usize) -> Pixels {
    px(QUOTE_RIGHT * depth.saturating_sub(1) as f32)
}

/// The left and right of the card around text inside `depth` cards, of which the card is the innermost, from `x` in a column `width` wide: the text box with 16 px of padding at the left and 18 px at the right.
pub fn card(depth: usize, x: Pixels, width: Pixels) -> (Pixels, Pixels) {
    let d = drawn_depth(depth, x, width).max(1);
    let left = x + px(QUOTE_INDENT * (d - 1) as f32);
    let right = width + px(CARD_BLEED) - right_inset(d);
    (left, right)
}
