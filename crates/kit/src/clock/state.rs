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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockEvent {
    Press(u32),
    Drag(u32),
    Release,
    Digit(u32),
    Step(i32),
    Mode(Mode),
    Enter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockPick {
    Changed(NaiveTime),
    Done(NaiveTime),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClockState {
    hour: u32,
    minute: u32,
    mode: Mode,
    typed: String,
    dragging: bool,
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

    pub fn show(&mut self, time: NaiveTime) {
        (self.hour, self.minute) = (time.hour(), time.minute());
        self.chosen = true;
    }

    pub fn set_time(&mut self, time: NaiveTime) {
        self.show(time);
        self.typed.clear();
    }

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

    fn with(&self, value: u32) -> NaiveTime {
        match self.mode {
            Mode::Hour => hm(value, self.minute),
            Mode::Minute => hm(self.hour, value),
        }
    }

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
