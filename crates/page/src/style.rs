//! Typography and colors, and text runs for a block's display text.
use crate::display::Display;
use gpui::{
    Font, FontStyle, FontWeight, Hsla, Pixels, StrikethroughStyle, TextRun, UnderlineStyle, font,
    hsla, px, rgb,
};
use org_model::{BlockKind, MarkKind, Rich};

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
/// The edge of a popover or card on the paper.
pub fn edge() -> Hsla {
    rgb(0x96928a).into()
}
pub fn paper() -> Hsla {
    rgb(0xfdfcfa).into()
}
/// Warm sienna: links, dates and picked choices; it sits with the
/// paper and the serif rather than against them.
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
            indent: px(org_text::columns(&item.indent) as f32 * 9. + 26.),
            ..body
        },
        BlockKind::Paragraph(p) => BlockStyle {
            indent: px(org_text::columns(&p.indent) as f32 * 9.),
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

/// Text runs covering `display.text`, from the block style, marks and atoms.
pub fn runs(rich: &Rich, display: &Display, style: &BlockStyle) -> Vec<TextRun> {
    let len = display.text.len();
    // Boundaries where any style may change, in display offsets.
    let mut cuts: Vec<usize> = vec![0, len];
    for m in &rich.marks {
        let r = display.range_to_display(m.range.clone());
        cuts.extend([r.start, r.end]);
    }
    for ins in &display.inserts {
        cuts.extend([ins.range.start, ins.range.end]);
    }
    cuts.retain(|c| *c <= len);
    cuts.sort_unstable();
    cuts.dedup();
    let mut runs = Vec::new();
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if a == b {
            continue;
        }
        let marks: Vec<&MarkKind> = rich
            .marks
            .iter()
            .filter(|m| {
                let r = display.range_to_display(m.range.clone());
                r.start <= a && b <= r.end
            })
            .map(|m| &m.kind)
            .collect();
        let atom = display.atoms().find(|(_, r)| r.start <= a && b <= r.end);
        let inactive = atom.is_some_and(|(m, _)| {
            let n = rich.text[..m].matches(org_model::ATOM).count();
            matches!(rich.atoms.get(n).map(|x| &x.kind), Some(org_model::AtomKind::Timestamp(t)) if !t.active)
        });
        let atom = atom.is_some();
        if display.ghosts().any(|r| r.start <= a && b <= r.end) {
            runs.push(TextRun {
                len: b - a,
                font: face(style.family, style.weight, false),
                color: muted(),
                background_color: None,
                underline: None,
                strikethrough: None,
            });
            continue;
        }
        let has = |k: &MarkKind| marks.contains(&k);
        let bold = has(&MarkKind::Bold);
        let code = has(&MarkKind::Code) || has(&MarkKind::Verbatim);
        let link = marks
            .iter()
            .any(|k| matches!(k, MarkKind::Link(_) | MarkKind::Url));
        let weight = if bold { FontWeight::BOLD } else { style.weight };
        let family = if code { MONO } else { style.family };
        let mut color = style.color;
        if link || atom {
            color = if inactive { muted() } else { accent() };
        }
        runs.push(TextRun {
            len: b - a,
            font: face(family, weight, has(&MarkKind::Italic)),
            color,
            background_color: (code || atom).then(chip),
            underline: (has(&MarkKind::Underline) || link).then(|| UnderlineStyle {
                thickness: px(1.),
                color: Some(if link { faint() } else { color }),
                wavy: false,
            }),
            strikethrough: has(&MarkKind::Strike).then(|| StrikethroughStyle {
                thickness: px(1.),
                color: Some(color),
            }),
        });
    }
    if runs.is_empty() {
        runs.push(TextRun {
            len: 0,
            font: face(style.family, style.weight, false),
            color: style.color,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
    }
    runs
}
