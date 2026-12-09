use chrono::NaiveDate;
use gpui::{Bounds, Pixels, Point};

pub const WIDTH: f32 = 252.;
pub const ROW: f32 = 32.;
pub const DOT: f32 = 30.;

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

pub fn day_at(
    bounds: Bounds<Pixels>,
    weeks: &[[NaiveDate; 7]],
    p: Point<Pixels>,
) -> Option<NaiveDate> {
    cell_at(bounds, weeks.len(), p).map(|(r, c)| weeks[r][c])
}
