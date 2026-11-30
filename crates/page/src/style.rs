//! Typography and colors, and text runs for a block's display text.
use gpui::{Font, FontStyle, FontWeight, Hsla, Pixels, font, hsla, px, rgb};
use org_model::BlockKind;

/// Prose face, bundled; the user's Emacs variable-pitch choice.
pub const SERIF: &str = "ETbb";
/// Code face, bundled.
pub const MONO: &str = "IBM Plex Mono";
/// Label face, bundled.
pub const SANS: &str = "Noto Sans";

pub fn ink() -> Hsla {
    rgb(0x1d1c1a).into()
}
pub fn muted() -> Hsla {
    rgb(0x696662).into()
}
pub fn faint() -> Hsla {
    rgb(0xc9c5bd).into()
}
/// The quiet 1 px edge of a popover or card at rest.
pub fn edge() -> Hsla {
    rgb(0xe3dfd7).into()
}
/// The focus ring: the accent, softened, at 3:1 on the paper.
pub fn ring() -> Hsla {
    accent().opacity(0.8)
}
pub fn paper() -> Hsla {
    rgb(0xfdfcfa).into()
}
/// Warm sienna: links, dates and picked choices; it sits with the paper and the serif rather than against them.
pub fn accent() -> Hsla {
    rgb(0x9b4a2c).into()
}
/// Quiet warnings: a dark amber that still reads on the paper.
pub fn warn() -> Hsla {
    rgb(0x8a590f).into()
}
pub fn chip() -> Hsla {
    rgb(0xefece6).into()
}
/// Behind code: a shade off the paper.
pub fn code_bg() -> Hsla {
    rgb(0xf3f0ea).into()
}

/// Colors and face for kit controls.
pub fn palette() -> ui_kit::Palette {
    ui_kit::Palette {
        ink: ink(),
        muted: muted(),
        faint: faint(),
        accent: accent(),
        paper: paper(),
        edge: edge(),
        ring: ring(),
        on_accent: paper(),
        hover: chip(),
        range: accent().opacity(0.12),
        chosen: crate::chips::chosen(),
        font: SANS,
    }
}

pub fn selection() -> Hsla {
    hsla(0.08, 0.7, 0.55, 0.22)
}

/// Layout and face of a block.
#[derive(Clone, Debug)]
pub struct BlockStyle {
    pub size: Pixels,
    pub line_height: Pixels,
    pub weight: FontWeight,
    pub family: &'static str,
    pub color: Hsla,
    /// Space above the block.
    pub above: Pixels,
    /// Left offset of the text, past any gutter.
    pub indent: Pixels,
}

pub const BODY: f32 = 17.;
/// Width of the key column of settings.
pub const SETTING_KEYS: f32 = 104.;

pub fn block_style(kind: &BlockKind) -> BlockStyle {
    let body = BlockStyle {
        size: px(BODY),
        line_height: px(BODY * 1.6),
        weight: FontWeight::NORMAL,
        family: SERIF,
        color: ink(),
        above: px(0.),
        indent: px(0.),
    };
    match kind {
        BlockKind::Heading(h) => heading(h.level),
        BlockKind::Title(_) => BlockStyle {
            size: px(32.),
            line_height: px(40.),
            weight: FontWeight::BOLD,
            above: px(0.),
            ..body
        },
        BlockKind::ListItem(item) => BlockStyle {
            indent: px(org_syntax::columns(&item.indent) as f32 * 9. + 26.),
            ..body
        },
        BlockKind::Paragraph(p) => BlockStyle {
            indent: px(org_syntax::columns(&p.indent) as f32 * 9.),
            above: px(2.),
            ..body
        },
        BlockKind::Footnote(_) => BlockStyle {
            size: px(14.),
            line_height: px(14. * 1.6),
            indent: px(26.),
            color: muted(),
            ..body
        },
        // Settings read as page properties: a key column, then the value.
        BlockKind::Keyword(_) => BlockStyle {
            size: px(14.),
            line_height: px(22.),
            family: SANS,
            indent: px(SETTING_KEYS),
            ..body
        },
        BlockKind::Verbatim(_) => BlockStyle {
            size: px(14.),
            line_height: px(14. * 1.55),
            family: MONO,
            above: px(14.),
            indent: px(12.),
            ..body
        },
        _ => BlockStyle {
            size: px(13.5),
            line_height: px(13.5 * 1.5),
            family: MONO,
            color: muted(),
            above: px(4.),
            ..body
        },
    }
}

/// Style of a heading of `level`.
pub fn heading(level: usize) -> BlockStyle {
    let (size, above) = match level {
        1 => (29., 30.),
        2 => (23., 24.),
        3 => (20., 18.),
        _ => (BODY, 14.),
    };
    BlockStyle {
        size: px(size),
        line_height: px(size * 1.3),
        weight: if level <= 2 {
            FontWeight::BOLD
        } else {
            FontWeight::SEMIBOLD
        },
        family: SERIF,
        color: ink(),
        above: px(above),
        indent: px(0.),
    }
}

/// Each family the app ships, the weights it ships in, and whether it ships italics.
pub const BUNDLED: &[(&str, &[u16], bool)] = &[
    (SERIF, &[400, 700], true),
    (MONO, &[400, 700], true),
    (SANS, &[400, 500, 600, 700], false),
];

/// The face to set text in: `family` at the shipped weight nearest `weight`, the heavier one on a tie, italic where the family ships italics.
pub fn face(family: &'static str, weight: FontWeight, italic: bool) -> Font {
    let (weights, italics) = BUNDLED
        .iter()
        .find(|(f, _, _)| *f == family)
        .map_or((&[400u16][..], false), |(_, w, i)| (*w, *i));
    let want = weight.0;
    let near = weights.iter().copied().min_by(|a, b| {
        let (da, db) = ((f32::from(*a) - want).abs(), (f32::from(*b) - want).abs());
        da.total_cmp(&db).then(b.cmp(a))
    });
    Font {
        weight: FontWeight(f32::from(near.unwrap_or(400))),
        style: if italic && italics {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        },
        ..font(family)
    }
}

/// The card a popover sits on.
pub(crate) fn card() -> gpui::Div {
    use gpui::Styled;
    ui_kit::raised(gpui::div(), &palette())
        .font_family(SANS)
        .text_size(gpui::px(13.))
        .text_color(ink())
}
