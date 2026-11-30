//! What a day shows, and the band under the days.
//!
//! A day shows one mark at most, from `look`. A picked day is a circle in
//! the darkest shade, the keyboard cursor a rounded square in a middle
//! shade, and the pointer's day a rounded square in the hover fill. The
//! cursor on a picked day is the picked fill one step darker. The band is painted
//! once per week, under the days, as one bar, so nothing divides the days
//! inside it. A picked end of the band is a cap, round away from the band.
use super::grid::DOT;
use crate::{Palette, solid};
use chrono::NaiveDate;
use gpui::{Bounds, Hsla, Pixels, point, px, size};

/// The calendar's fills, from the lightest to the darkest.
#[derive(Clone, Copy, Debug)]
pub struct Shades {
    /// The days between the ends of a range.
    pub band: Hsla,
    /// The keyboard cursor.
    pub cursor: Hsla,
    /// A picked day, under text in `on_accent`.
    pub picked: Hsla,
}

pub fn shades(p: &Palette) -> Shades {
    Shades {
        band: solid(p.range, p.paper),
        cursor: solid(p.accent.opacity(0.3), p.paper),
        picked: p.accent,
    }
}

/// The corner radius of the rounded square for the cursor and the hover.
pub const SQUIRCLE: f32 = 9.;

/// One bar of the band: where it is, and which of its ends are round.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BandBar {
    pub bounds: Bounds<Pixels>,
    pub round_left: bool,
    pub round_right: bool,
}

/// The band's bars for `weeks` drawn in `bounds`: in each week, one bar.
/// At the band's first and last day it ends round, under that day's cap;
/// where the band goes on into the week before or after, it runs flat to
/// the week's edge.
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

/// Which sides of a picked day are round: an end of a band is round away
/// from the band and flat toward it; a day alone is a circle.
pub fn cap(day: NaiveDate, band: Option<(NaiveDate, NaiveDate)>) -> (bool, bool) {
    match band {
        Some((a, b)) if a < b && day == a => (true, false),
        Some((a, b)) if a < b && day == b => (false, true),
        _ => (true, true),
    }
}
