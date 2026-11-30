//! A month calendar with month and year views. Its owner keeps the
//! [`CalendarState`] and decides what each [`CalendarEvent`] picks.
mod day;
mod grid;
mod state;
mod view;

pub use day::{DayMark, SQUIRCLE, Shades, band_bars, day_mark, shades};
pub use grid::{DOT, ROW, WIDTH, cell_at, day_at};
pub use state::{CalendarEvent, CalendarState, CalendarView, Nav, weeks};
pub use view::{Calendar, other_month};
