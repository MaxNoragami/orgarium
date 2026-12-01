//! A month calendar with month and year views. Its owner keeps the
//! [`CalendarState`] and decides what each [`CalendarEvent`] picks.
mod day;
mod grid;
mod periods;
mod pointer;
mod state;
mod view;

pub use day::{BandBar, SQUIRCLE, Shades, band_bars, cap, shades};
pub use grid::{DOT, ROW, WIDTH, cell_at, day_at};
pub use pointer::SLOP;
pub use state::{CalendarEvent, CalendarState, CalendarView, Nav, weeks};
pub use view::{Calendar, other_month};
