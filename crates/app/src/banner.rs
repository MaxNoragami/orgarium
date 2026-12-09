use gpui::{Div, Hsla, IntoElement, ParentElement, Styled, div, px, svg};
use note_page::style;
use std::sync::Arc;

const WIRES: &[u8] = include_bytes!("../../../assets/logo/banner-wires.svg");
const LETTERS: &[u8] = include_bytes!("../../../assets/logo/banner-letters.svg");
const SIZE: (f32, f32) = (1546., 478.);
const MARK_WIRES: &[u8] = include_bytes!("../../../assets/logo/mark-wires.svg");
const MARK_LETTER: &[u8] = include_bytes!("../../../assets/logo/mark-letter.svg");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    Accent,
    Text,
}

impl Ink {
    pub fn color(self) -> Hsla {
        match self {
            Ink::Accent => style::accent(),
            Ink::Text => style::ink(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Banner {
    size: (f32, f32),
    layers: Vec<(Arc<[u8]>, Ink)>,
}

impl Banner {
    pub fn new(size: (f32, f32), layers: Vec<(Arc<[u8]>, Ink)>) -> Self {
        Banner { size, layers }
    }

    pub fn orgarium() -> Self {
        let layers = vec![(WIRES.into(), Ink::Accent), (LETTERS.into(), Ink::Text)];
        Self::new(SIZE, layers)
    }

    pub fn draw(&self, max_width: f32) -> impl IntoElement {
        div()
            .relative()
            .w(px(max_width))
            .max_w_full()
            .aspect_ratio(self.size.0 / self.size.1)
            .children(
                self.layers
                    .iter()
                    .map(|(bytes, ink)| layer(bytes, ink.color())),
            )
    }
}

pub fn mark(side: f32, wires: Hsla, letter: Hsla) -> Div {
    div()
        .relative()
        .size(px(side))
        .child(layer(MARK_WIRES, wires))
        .child(layer(MARK_LETTER, letter))
}

fn layer(bytes: &[u8], color: Hsla) -> impl IntoElement {
    svg()
        .data(bytes)
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .text_color(color)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_banner_states_the_size_its_layers_are_drawn_at() {
        let head = format!(r#"width="{}" height="{}""#, SIZE.0, SIZE.1);
        for layer in [WIRES, LETTERS] {
            assert!(String::from_utf8_lossy(layer).contains(&head), "{head}");
        }
    }
}
