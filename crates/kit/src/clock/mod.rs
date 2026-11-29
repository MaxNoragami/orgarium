//! A clock-face time picker: pick the hour on a dial (1–12 outside,
//! 13–00 inside), then the minute; or type digits, or use the arrows.
mod state;
mod view;

pub use state::{ClockEvent, ClockState, Mode};
pub use view::Clock;
