//! What a day shows, and the band under the days.
//!
//! A day shows one mark at most. A picked day is a circle in the darkest
//! shade, the keyboard cursor a rounded square in a middle shade, and the
//! pointer's day a rounded square in the hover fill. The band is painted
//! once per week, under the days, as one bar with round ends, so nothing
//! divides the days inside it.
use super::grid::DOT;
use crate::{Palette, solid};
use chrono::NaiveDate;
use gpui::{Bounds, Hsla, Pixels, point, px, size};

/// The one mark a day shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DayMark {
    Picked,
    Cursor,
    Hover,
    None,
}

/// Which mark a day shows: picked wins over the keyboard's cursor, and the
/// cursor shows only while the keyboard is in use, the hover only while not.
pub fn day_mark(picked: bool, cursor: bool, hovered: bool, keyboard: bool) -> DayMark {
    match (picked, cursor && keyboard, hovered && !keyboard) {
        (true, ..) => DayMark::Picked,
        (false, true, _) => DayMark::Cursor,
        (false, false, true) => DayMark::Hover,
        _ => DayMark::None,
    }
}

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

/// The band's bars for `weeks` drawn in `bounds`: in each week, one bar
/// from the first band day's circle to the last's, round at both ends.
pub fn band_bars(
    bounds: Bounds<Pixels>,
    weeks: &[[NaiveDate; 7]],
    band: Option<(NaiveDate, NaiveDate)>,
) -> Vec<Bounds<Pixels>> {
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
            let x0 = cell * (first as f32 + 0.5) - DOT / 2.;
            let x1 = cell * (last as f32 + 0.5) + DOT / 2.;
            let y = row * r as f32 + (row - DOT) / 2.;
            Some(Bounds::new(
                point(bounds.left() + px(x0), bounds.top() + px(y)),
                size(px(x1 - x0), px(DOT)),
            ))
        })
        .collect()
}
