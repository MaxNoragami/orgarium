//! Text turned a quarter turn clockwise, read top to bottom with the letters' tops to the right, as on a book's
//! spine. GPUI lays text out only across, so the text is drawn from the font's own outlines as an SVG path, which
//! GPUI then paints in the text's colour, as an icon.
use gpui::{AnyElement, Hsla, IntoElement, Styled, px, svg};
use std::fmt::Write;
use ttf_parser::{Face, OutlineBuilder};

/// The text, turned: its SVG, and its width and height in px.
#[derive(Clone, Debug, PartialEq)]
pub struct Turned {
    pub svg: Vec<u8>,
    pub width: f32,
    pub height: f32,
}

/// `text` in the face `font` at `size` px, turned, cut short with an ellipsis to fit in `room` px. None if the font
/// does not read or has none of the text's letters.
pub fn turn(font: &[u8], text: &str, size: f32, room: f32) -> Option<Turned> {
    let face = Face::parse(font, 0).ok()?;
    let scale = size / face.units_per_em() as f32;
    let advance = |c: char| {
        let glyph = face.glyph_index(c)?;
        Some((glyph, face.glyph_hor_advance(glyph)? as f32 * scale))
    };
    let mut glyphs: Vec<_> = text.chars().filter_map(advance).collect();
    let length = |g: &[(ttf_parser::GlyphId, f32)]| g.iter().map(|(_, a)| a).sum::<f32>();
    if length(&glyphs) > room {
        let ellipsis = advance('…')?;
        while !glyphs.is_empty() && length(&glyphs) + ellipsis.1 > room {
            glyphs.pop();
        }
        glyphs.push(ellipsis);
    }
    if glyphs.is_empty() {
        return None;
    }
    let (ascent, descent) = (face.ascender() as f32, face.descender() as f32);
    let width = (ascent - descent) * scale;
    let mut path = Turn {
        out: String::new(),
        scale,
        descent,
        pen: 0.,
    };
    for (glyph, step) in &glyphs {
        face.outline_glyph(*glyph, &mut path);
        path.pen += step;
    }
    let height = path.pen;
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}"><path fill="#000" d="{}"/></svg>"##,
        path.out
    );
    Some(Turned {
        svg: svg.into_bytes(),
        width,
        height,
    })
}

/// `text` turned, in `color`, as [`turn`] makes it; nothing where it cannot be made.
pub fn sideways(font: &[u8], text: &str, size: f32, room: f32, color: Hsla) -> Option<AnyElement> {
    let t = turn(font, text, size, room)?;
    Some(
        svg()
            .data(&t.svg)
            .w(px(t.width))
            .h(px(t.height))
            .flex_none()
            .text_color(color)
            .into_any_element(),
    )
}

/// Glyph outlines, from font units with y up across the line, to px turned clockwise: a point at `x` along the line
/// and `y` above the baseline lands `y - descent` from the left and `x` from the top.
struct Turn {
    out: String,
    scale: f32,
    descent: f32,
    /// How far along the line the glyph being drawn starts, in px.
    pen: f32,
}

impl Turn {
    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        ((y - self.descent) * self.scale, self.pen + x * self.scale)
    }

    fn point(&mut self, x: f32, y: f32) {
        let (a, b) = self.at(x, y);
        let _ = write!(self.out, " {a:.2} {b:.2}");
    }
}

impl OutlineBuilder for Turn {
    fn move_to(&mut self, x: f32, y: f32) {
        self.out.push('M');
        self.point(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.out.push('L');
        self.point(x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.out.push('Q');
        self.point(x1, y1);
        self.point(x, y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.out.push('C');
        self.point(x1, y1);
        self.point(x2, y2);
        self.point(x, y);
    }

    fn close(&mut self) {
        self.out.push('Z');
    }
}
