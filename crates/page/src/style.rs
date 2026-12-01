//! Typography and colors, and text runs for a block's display text.
use gpui::{Font, FontStyle, FontWeight, Hsla, Pixels, font, hsla, px, rgb};
use org_text::Look;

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
/// Behind a setting's row under the pointer: the kit's hover fill, the lighter of the marks.
pub fn hover() -> Hsla {
    ui_kit::look::hover(&palette())
}
/// The warm tint of a quote's card, laid over what is below it.
pub fn quote_bg() -> Hsla {
    hsla(0.09, 0.5, 0.45, 0.075)
}

/// The fill of a quote's card inside `shade` others: the tint on the paper, and on a card inside a card once more. Deeper cards take that second shade, so text on any card, selected or not, keeps 4.5:1.
pub fn quote_fill(shade: usize) -> Hsla {
    let first = ui_kit::solid(quote_bg(), paper());
    match shade {
        0 => first,
        _ => ui_kit::solid(quote_bg(), first),
    }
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

/// The selection over the opaque `fill`: as strong as the selection on the paper, or less where that would leave muted, accent, or ink text on it under 4.5:1, as on a quote's card.
pub fn selection_over(fill: Hsla) -> Hsla {
    let base = selection();
    let reads = |a: f32| {
        let on = ui_kit::solid(base.opacity(a / base.a), fill);
        [muted(), accent(), ink()]
            .iter()
            .all(|t| ui_kit::look::contrast(*t, on) >= 4.5)
    };
    let steps = (0..=22).map(|n| base.a - n as f32 * 0.01);
    let a = steps.clone().find(|a| reads(*a)).unwrap_or(0.);
    base.opacity(a / base.a)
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
/// The narrowest a quote's text gets: deeper quotes are drawn on the deepest card that leaves their text this wide.
pub const QUOTE_MIN: f32 = 160.;
/// How far a quote's card inside another stops short of that one's right edge.
pub const QUOTE_RIGHT: f32 = 8.;
/// Width of the key column of settings.
pub const SETTING_KEYS: f32 = 104.;
/// The height of a setting's row: at least 28 px, so the pointer finds it.
pub const SETTING_ROW: f32 = 28.;

/// Whether a date in a block of `style` is set as a chip is, in the label face at the chips' size: in a heading and the title, whose text is larger than the body's.
pub fn chip_dates(style: &BlockStyle) -> bool {
    style.size > px(BODY) && style.family != SANS
}

/// How a block of `look` is set.
pub fn block_style(look: Look) -> BlockStyle {
    let body = BlockStyle {
        size: px(BODY),
        line_height: px(BODY * 1.6),
        weight: FontWeight::NORMAL,
        family: SERIF,
        color: ink(),
        above: px(0.),
        indent: px(0.),
    };
    match look {
        Look::Heading(level) => heading(level),
        Look::Title => BlockStyle {
            size: px(32.),
            line_height: px(40.),
            weight: FontWeight::BOLD,
            ..body
        },
        Look::Item => body,
        Look::Paragraph => BlockStyle {
            above: px(2.),
            ..body
        },
        Look::Footnote => BlockStyle {
            size: px(14.),
            line_height: px(14. * 1.6),
            indent: px(26.),
            color: muted(),
            ..body
        },
        // Settings read as page properties: a key column, then the value, in rows tall enough to point at.
        Look::Setting => BlockStyle {
            size: px(14.),
            line_height: px(SETTING_ROW),
            family: SANS,
            indent: px(SETTING_KEYS),
            ..body
        },
        Look::Planning | Look::Properties => BlockStyle {
            size: px(12.5),
            line_height: px(26.),
            family: SANS,
            color: muted(),
            ..body
        },
        Look::Code => BlockStyle {
            size: code_size(SERIF, px(BODY)),
            line_height: px(22.),
            family: MONO,
            above: px(14.),
            indent: px(12.),
            ..body
        },
        // A quote's fences are its card's padding: short rows, in which they open as text.
        Look::QuoteOpen | Look::QuoteClose => BlockStyle {
            size: px(12.),
            line_height: px(16.),
            family: MONO,
            color: muted(),
            above: px(if look == Look::QuoteOpen { 10. } else { 0. }),
            ..body
        },
        Look::Literal => BlockStyle {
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

/// The x-height of `family` in ems, from its regular face's `OS/2` table.
pub fn x_height(family: &str) -> f32 {
    match family {
        SERIF => 0.433,
        MONO => 0.516,
        _ => 0.536,
    }
}

/// The size to set code in among text of `family` at `size`: the size that gives IBM Plex Mono the same x-height, to a quarter pixel, so code sits in the line as its letters do. A code block takes it from the body text.
pub fn code_size(family: &str, size: Pixels) -> Pixels {
    let exact = f32::from(size) * x_height(family) / x_height(MONO);
    px((exact * 4.).round() / 4.)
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

/// The card a popover sits on, recorded as a raised surface: its users set no fill, edge, corners, or shadow of their own.
pub(crate) fn card() -> gpui::Div {
    use gpui::Styled;
    use ui_kit::Probed;
    ui_kit::raised(gpui::div(), &palette())
        .font_family(SANS)
        .text_size(gpui::px(13.))
        .text_color(ink())
        .surfaced()
}
