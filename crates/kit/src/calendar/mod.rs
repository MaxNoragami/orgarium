//! A month calendar with month and year views. Its owner keeps the
//! [`CalendarState`] and decides what each [`CalendarEvent`] picks.
mod grid;
mod state;
mod view;

pub use grid::{DOT, ROW, WIDTH, cell_at, day_at, halves};
pub use state::{CalendarEvent, CalendarState, CalendarView, Nav, weeks};
pub use view::{Calendar, other_month};
