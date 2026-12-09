use crate::markers::Marker;
use crate::style::{self, BlockStyle};
use gpui::{Pixels, Point, ShapedLine, TextRun, Window, point, px};
use org_text::{Bullet, Piece, Shown, Widget};

pub struct Gutter {
    pub marker: Marker,
    pub center: Point<Pixels>,
    pub size: Pixels,
    pub checkbox: bool,
}

const BULLET_COLUMN: f32 = 18.;

const ITEM_GAP: f32 = 14.;
const NUMBER_GAP: f32 = 6.;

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

fn number(n: &str, style: &BlockStyle, window: &Window) -> ShapedLine {
    let run = TextRun {
        len: n.len(),
        font: style::face(style.family, style.weight, false),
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

pub(super) fn optical_middle(window: &Window, style: &BlockStyle, fraction: f32) -> Pixels {
    let font = style::face(style.family, style.weight, false);
    let ts = window.text_system();
    let id = ts.resolve_font(&font);
    let (ascent, descent) = (ts.ascent(id, style.size), ts.descent(id, style.size).abs());
    let baseline = (style.line_height - ascent - descent) / 2. + ascent;
    baseline - style.size * fraction
}
