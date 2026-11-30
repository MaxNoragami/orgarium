//! A clock-face time picker: pick the hour on a dial (1–12 outside,
//! 13–00 inside), then the minute; or type digits, or use the arrows. Its
//! owner keeps the [`ClockState`] and decides which proposed times it takes.
mod state;
mod view;

pub use state::{ClockEvent, ClockPick, ClockState, Mode, dial_value};
pub use view::Clock;
