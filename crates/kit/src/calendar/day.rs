use super::grid::DOT;
use crate::{Palette, solid};
use chrono::NaiveDate;
use gpui::{Bounds, Hsla, Pixels, point, px, size};

#[derive(Clone, Copy, Debug)]
pub struct Shades {
    pub band: Hsla,
    pub cursor: Hsla,
    pub picked: Hsla,
}

pub fn shades(p: &Palette) -> Shades {
    Shades {
        band: solid(p.range, p.paper),
        cursor: solid(p.accent.opacity(0.3), p.paper),
        picked: p.accent,
    }
}

pub const SQUIRCLE: f32 = 9.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BandBar {
    pub bounds: Bounds<Pixels>,
    pub round_left: bool,
    pub round_right: bool,
}

pub fn band_bars(
    bounds: Bounds<Pixels>,
    weeks: &[[NaiveDate; 7]],
    band: Option<(NaiveDate, NaiveDate)>,
) -> Vec<BandBar> {
    let Some((a, b)) = band.filter(|(a, b)| a < b) else {
        return Vec::new();
    };
    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let (cell, row) = (w / 7., h / weeks.len().max(1) as f32);
    let within = |d: &NaiveDate| a <= *d && *d <= b;
    weeks
        .iter()
        .enumerate()
        .filter_map(|(r, week)| {
            let first = week.iter().position(within)?;
            let last = week.iter().rposition(within)?;
            let (round_left, round_right) = (week[first] == a, week[last] == b);
            let x0 = match round_left {
                true => cell * (first as f32 + 0.5) - DOT / 2.,
                false => cell * first as f32,
            };
            let x1 = match round_right {
                true => cell * (last as f32 + 0.5) + DOT / 2.,
                false => cell * (last + 1) as f32,
            };
            let y = row * r as f32 + (row - DOT) / 2.;
            Some(BandBar {
                bounds: Bounds::new(
                    point(bounds.left() + px(x0), bounds.top() + px(y)),
                    size(px(x1 - x0), px(DOT)),
                ),
                round_left,
                round_right,
            })
        })
        .collect()
}

pub fn cap(day: NaiveDate, band: Option<(NaiveDate, NaiveDate)>) -> (bool, bool) {
    match band {
        Some((a, b)) if a < b && day == a => (true, false),
        Some((a, b)) if a < b && day == b => (false, true),
        _ => (true, true),
    }
}
