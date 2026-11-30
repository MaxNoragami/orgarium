//! The clock's state: the hour and minute shown, the field in focus, typed
//! digits and a drag on the dial. The owner keeps it, applies the clock's
//! events to it, and decides which proposed times it takes.
use chrono::{NaiveTime, Timelike};
use std::f32::consts::PI;

pub(super) const DIAL: f32 = 232.;
pub(super) const OUTER: f32 = 92.;
pub(super) const INNER: f32 = 62.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Hour,
    Minute,
}

/// What the clock tells its owner: one event per press, move, release,
/// key or digit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockEvent {
    /// The dial pressed at an hour (0–23) or a minute, for the mode.
    Press(u32),
    /// The pointer moved over an hour or a minute with the button down.
    Drag(u32),
    /// The dial let go.
    Release,
    /// A digit typed.
    Digit(u32),
    /// Up or Down: the field in focus stepped by this much.
    Step(i32),
    /// The hour or the minute field chosen.
    Mode(Mode),
    /// Enter or Space.
    Enter,
}

/// A time the clock proposes; the owner shows the one it takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockPick {
    /// The time changed (dial, arrows or digits).
    Changed(NaiveTime),
    /// Enter on the minutes: this time, and done.
    Done(NaiveTime),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClockState {
    hour: u32,
    minute: u32,
    mode: Mode,
    /// Digits typed so far in the current field.
    typed: String,
    dragging: bool,
    /// Has a time been chosen? Until then the shown time is only a
    /// suggestion, drawn in grey.
    chosen: bool,
}

fn hm(hour: u32, minute: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(hour % 24, minute % 60, 0).unwrap_or_default()
}

impl ClockState {
    pub fn new(time: NaiveTime) -> Self {
        Self {
            hour: time.hour(),
            minute: time.minute(),
            mode: Mode::Hour,
            typed: String::new(),
            dragging: false,
            chosen: true,
        }
    }

    pub fn time(&self) -> NaiveTime {
        hm(self.hour, self.minute)
    }
    pub fn hour(&self) -> u32 {
        self.hour
    }
    pub fn minute(&self) -> u32 {
        self.minute
    }

    /// Show `time` as chosen, keeping digits being typed.
    pub fn show(&mut self, time: NaiveTime) {
        (self.hour, self.minute) = (time.hour(), time.minute());
        self.chosen = true;
    }

    /// Show `time` as chosen, starting a new entry.
    pub fn set_time(&mut self, time: NaiveTime) {
        self.show(time);
        self.typed.clear();
    }

    /// Suggest `time` without choosing it: shown in grey until changed.
    pub fn suggest(&mut self, time: NaiveTime) {
        self.set_time(time);
        self.chosen = false;
    }

    pub fn is_chosen(&self) -> bool {
        self.chosen
    }
    pub fn mode(&self) -> Mode {
        self.mode
    }
    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.typed.clear();
    }

    /// The time with the field in focus set to `value`.
    fn with(&self, value: u32) -> NaiveTime {
        match self.mode {
            Mode::Hour => hm(value, self.minute),
            Mode::Minute => hm(self.hour, value),
        }
    }

    /// Follow `e`: change the field, take digits, and propose a time.
    /// The shown time changes only when the owner shows one.
    pub fn apply(&mut self, e: &ClockEvent) -> Option<ClockPick> {
        let changed = |t| Some(ClockPick::Changed(t));
        match *e {
            ClockEvent::Press(v) => {
                self.dragging = true;
                self.typed.clear();
                changed(self.with(v))
            }
            ClockEvent::Drag(v) if self.dragging => changed(self.with(v)),
            ClockEvent::Drag(_) => None,
            // An hour let go moves on to the minutes; a minute stays until
            // Done, so the choice can be checked first.
            ClockEvent::Release => {
                if std::mem::take(&mut self.dragging) && self.mode == Mode::Hour {
                    self.set_mode(Mode::Minute);
                }
                None
            }
            ClockEvent::Digit(d) => self.digit(d),
            ClockEvent::Step(by) => {
                self.typed.clear();
                let v = match self.mode {
                    Mode::Hour => (self.hour as i32 + by).rem_euclid(24),
                    Mode::Minute => (self.minute as i32 + by).rem_euclid(60),
                };
                changed(self.with(v as u32))
            }
            ClockEvent::Mode(m) => {
                self.set_mode(m);
                None
            }
            ClockEvent::Enter => match self.mode {
                Mode::Hour => {
                    self.set_mode(Mode::Minute);
                    None
                }
                Mode::Minute => Some(ClockPick::Done(self.time())),
            },
        }
    }

    /// A typed digit: two make an hour (or one above 2), then the minutes.
    fn digit(&mut self, d: u32) -> Option<ClockPick> {
        self.typed.push(char::from_digit(d % 10, 10).unwrap_or('0'));
        let n: u32 = self.typed.parse().unwrap_or(0);
        let t = match self.mode {
            Mode::Hour => {
                let t = hm(n.min(23), self.minute);
                if self.typed.len() == 2 || n > 2 {
                    self.set_mode(Mode::Minute);
                }
                t
            }
            Mode::Minute if self.typed.len() == 1 => hm(self.hour, n * 10),
            Mode::Minute => {
                self.typed.clear();
                hm(self.hour, n.min(59))
            }
        };
        Some(ClockPick::Changed(t))
    }
}

/// The hour (0–23) or minute at `(dx, dy)` from the dial's centre.
pub fn dial_value(dx: f32, dy: f32, mode: Mode) -> u32 {
    let angle = dx.atan2(-dy).rem_euclid(2. * PI);
    let r = (dx * dx + dy * dy).sqrt();
    match mode {
        Mode::Hour => {
            let k = ((angle / (PI / 6.)).round() as u32) % 12;
            let inner = r < (OUTER + INNER) / 2.;
            match (inner, k) {
                (false, 0) => 12,
                (false, k) => k,
                (true, 0) => 0,
                (true, k) => k + 12,
            }
        }
        Mode::Minute => ((angle / (PI / 30.)).round() as u32) % 60,
    }
}
