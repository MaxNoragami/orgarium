//! Where the days sit: the grid of weeks, which day a point is on, and
//! how the band between two days is drawn.
use chrono::NaiveDate;
use gpui::{Bounds, Pixels, Point};

/// The calendar's width; each day is a seventh of it.
pub const WIDTH: f32 = 252.;
/// The height of a week's row. The rows touch, so the days tile the grid.
pub const ROW: f32 = 32.;
/// The circle drawn for a day, centred in its cell.
pub const DOT: f32 = 30.;

/// The week and the weekday column under `p` in a grid of `rows` weeks
/// drawn in `bounds`. The cells tile the grid, each covering half the gap
/// to its neighbours, so every point inside the grid is on a day.
pub fn cell_at(bounds: Bounds<Pixels>, rows: usize, p: Point<Pixels>) -> Option<(usize, usize)> {
    let x = f32::from(p.x - bounds.left());
    let y = f32::from(p.y - bounds.top());
    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    if rows == 0 || !(0. ..w).contains(&x) || !(0. ..h).contains(&y) {
        return None;
    }
    let col = ((x / w * 7.) as usize).min(6);
    let row = ((y / h * rows as f32) as usize).min(rows - 1);
    Some((row, col))
}

/// The day under `p`, of `weeks` drawn in `bounds`.
pub fn day_at(
    bounds: Bounds<Pixels>,
    weeks: &[[NaiveDate; 7]],
    p: Point<Pixels>,
) -> Option<NaiveDate> {
    cell_at(bounds, weeks.len(), p).map(|(r, c)| weeks[r][c])
}

/// Which halves of `day`, in column `col`, the band covers: toward an
/// end it stops at the circle, and at a week's edge it ends rounded.
pub fn halves(band: Option<(NaiveDate, NaiveDate)>, day: NaiveDate, col: usize) -> (bool, bool) {
    match band {
        Some((a, b)) if a < b && a <= day && day <= b => (
            day > a && !(day == b && col == 0),
            day < b && !(day == a && col == 6),
        ),
        _ => (false, false),
    }
}
