use super::layout::QUOTE_INDENT;
use crate::style::{QUOTE_MIN, QUOTE_RIGHT};
use gpui::{Pixels, px};

const CARD_BLEED: f32 = 10.;
const ROW_END: f32 = 8.;

pub fn drawn_depth(depth: usize, x: Pixels, width: Pixels) -> usize {
    (0..=depth)
        .rev()
        .find(|&d| text_width(d, x, width) >= px(QUOTE_MIN))
        .unwrap_or(0)
}

fn text_width(depth: usize, x: Pixels, width: Pixels) -> Pixels {
    width - px(ROW_END) - right_inset(depth) - x - px(QUOTE_INDENT * depth as f32)
}

pub fn right_inset(depth: usize) -> Pixels {
    px(QUOTE_RIGHT * depth.saturating_sub(1) as f32)
}

pub fn card(depth: usize, x: Pixels, width: Pixels) -> (Pixels, Pixels) {
    let d = drawn_depth(depth, x, width).max(1);
    let left = x + px(QUOTE_INDENT * (d - 1) as f32);
    let right = width + px(CARD_BLEED) - right_inset(d);
    (left, right)
}
