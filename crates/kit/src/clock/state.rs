//! The clock's state: the hour and minute, the field in focus, typed
//! digits, the limits, and what it tells its owner.
use chrono::{NaiveTime, Timelike};
use gpui::{Bounds, Context, EventEmitter, FocusHandle, Pixels, Point};
use std::{cell::Cell, f32::consts::PI, rc::Rc};

pub(super) const DIAL: f32 = 232.;
pub(super) const OUTER: f32 = 92.;
pub(super) const INNER: f32 = 62.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Hour,
    Minute,
}

pub enum ClockEvent {
    /// The time changed (dial, arrows or digits).
    Changed(NaiveTime),
    /// Enter on the minutes.
    Done(NaiveTime),
}

pub struct ClockState {
    pub focus_handle: FocusHandle,
    pub(super) hour: u32,
    pub(super) minute: u32,
    pub(super) mode: Mode,
    /// Digits typed so far in the current field.
    pub(super) typed: String,
    pub(super) dial: Rc<Cell<Bounds<Pixels>>>,
    pub(super) dragging: bool,
    /// Has a time been chosen? Until then the shown time is only a
    /// suggestion, drawn in grey.
    pub(super) chosen: bool,
    /// Times that can be picked, inclusive (an end after its start).
    pub(super) limits: (Option<NaiveTime>, Option<NaiveTime>),
    /// One time outside the limits that can still be picked.
    pub(super) also: Option<NaiveTime>,
}

impl EventEmitter<ClockEvent> for ClockState {}

impl ClockState {
    pub fn new(time: NaiveTime, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            hour: time.hour(),
            minute: time.minute(),
            mode: Mode::Hour,
            typed: String::new(),
            dial: Rc::default(),
            dragging: false,
            chosen: true,
            limits: (None, None),
            also: None,
        }
    }

    pub fn time(&self) -> NaiveTime {
        NaiveTime::from_hms_opt(self.hour, self.minute, 0).unwrap_or_default()
    }
    /// Show `time`, without emitting.
    pub fn set_time(&mut self, time: NaiveTime, cx: &mut Context<Self>) {
        (self.hour, self.minute) = (time.hour(), time.minute());
        self.typed.clear();
        self.chosen = true;
        cx.notify();
    }

    /// Suggest `time` without choosing it: shown in grey until changed.
    pub fn suggest(&mut self, time: NaiveTime, cx: &mut Context<Self>) {
        self.set_time(time, cx);
        self.chosen = false;
    }

    pub fn is_chosen(&self) -> bool {
        self.chosen
    }
    pub fn mode(&self) -> Mode {
        self.mode
    }
    pub fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.mode = mode;
        self.typed.clear();
        cx.notify();
    }

    /// Only times from `min` to `max` can be picked; others show disabled.
    pub fn set_limits(&mut self, min: Option<NaiveTime>, max: Option<NaiveTime>) {
        self.limits = (min, max);
    }

    /// `time` can be picked even outside the limits.
    pub fn also_allow(&mut self, time: Option<NaiveTime>) {
        self.also = time;
    }

    /// Can `hour`, or `hour:minute`, be picked?
    pub fn allows(&self, hour: u32, minute: Option<u32>) -> bool {
        let also = self
            .also
            .is_some_and(|t| t.hour() == hour && minute.is_none_or(|m| t.minute() == m));
        let (lo, hi) = self.limits;
        let at = |m: u32| NaiveTime::from_hms_opt(hour, m, 0).unwrap_or_default();
        let (first, last) = match minute {
            Some(m) => (at(m), at(m)),
            None => (at(0), at(59)),
        };
        also || lo.is_none_or(|lo| last >= lo) && hi.is_none_or(|hi| first <= hi)
    }

    /// The nearest time to `t` inside the limits, or the exception if `t`
    /// is outside them in the exception's hour.
    pub(super) fn within(&self, mut t: NaiveTime) -> NaiveTime {
        let inside =
            self.limits.0.is_none_or(|lo| t >= lo) && self.limits.1.is_none_or(|hi| t <= hi);
        match self.also {
            Some(also) if also == t || !inside && also.hour() == t.hour() => return also,
            _ => {}
        }
        if let Some(lo) = self.limits.0 {
            t = t.max(lo);
        }
        if let Some(hi) = self.limits.1 {
            t = t.min(hi);
        }
        t
    }

    pub(super) fn set(&mut self, hour: u32, minute: u32, cx: &mut Context<Self>) {
        let t = NaiveTime::from_hms_opt(hour % 24, minute % 60, 0).unwrap_or_default();
        let t = self.within(t);
        let (hour, minute) = (t.hour(), t.minute());
        (self.hour, self.minute) = (hour, minute);
        self.chosen = true;
        cx.emit(ClockEvent::Changed(self.time()));
        cx.notify();
    }

    /// Step the field in focus by `by`.
    pub fn step(&mut self, by: i32, cx: &mut Context<Self>) {
        self.typed.clear();
        match self.mode {
            Mode::Hour => self.set(
                (self.hour as i32 + by).rem_euclid(24) as u32,
                self.minute,
                cx,
            ),
            Mode::Minute => self.set(
                self.hour,
                (self.minute as i32 + by).rem_euclid(60) as u32,
                cx,
            ),
        }
    }

    /// Enter: from the hour go on to the minutes; on the minutes, done.
    pub fn confirm(&mut self, cx: &mut Context<Self>) {
        match self.mode {
            Mode::Hour => self.set_mode(Mode::Minute, cx),
            Mode::Minute => {
                let t = self.within(self.time());
                if t != self.time() || !self.chosen {
                    self.set(t.hour(), t.minute(), cx);
                }
                cx.emit(ClockEvent::Done(t));
            }
        }
    }

    /// A typed digit: two make an hour (or one above 2), then the minutes.
    pub fn digit(&mut self, d: u32, cx: &mut Context<Self>) {
        self.typed.push(char::from_digit(d, 10).unwrap_or('0'));
        let n: u32 = self.typed.parse().unwrap_or(0);
        match self.mode {
            Mode::Hour => {
                self.set(n.min(23), self.minute, cx);
                if self.typed.len() == 2 || n > 2 {
                    self.set_mode(Mode::Minute, cx);
                }
            }
            Mode::Minute => {
                if self.typed.len() == 1 {
                    self.set(self.hour, n * 10, cx);
                } else {
                    self.set(self.hour, n.min(59), cx);
                    self.typed.clear();
                }
            }
        }
    }

    /// The dial let go: an hour picked moves on to the minutes; a minute
    /// stays until Done, so the choice can be checked first.
    pub(super) fn release(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.dragging) && self.mode == Mode::Hour {
            self.set_mode(Mode::Minute, cx);
        }
    }

    /// The value under `p` on the dial, for the current mode.
    pub(super) fn pick_at(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) {
        let b = self.dial.get();
        let c = b.center();
        let (dx, dy) = (f32::from(p.x - c.x), f32::from(p.y - c.y));
        let angle = dx.atan2(-dy).rem_euclid(2. * PI);
        let r = (dx * dx + dy * dy).sqrt();
        match self.mode {
            Mode::Hour => {
                let k = ((angle / (PI / 6.)).round() as u32) % 12;
                let inner = r < (OUTER + INNER) / 2.;
                let hour = match (inner, k) {
                    (false, 0) => 12,
                    (false, k) => k,
                    (true, 0) => 0,
                    (true, k) => k + 12,
                };
                self.set(hour, self.minute, cx);
            }
            Mode::Minute => {
                let m = ((angle / (PI / 30.)).round() as u32) % 60;
                self.set(self.hour, m, cx);
            }
        }
    }
}
