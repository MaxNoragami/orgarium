use super::limits::{self, allows_day, allows_time};
use super::stamp::*;
use chrono::{NaiveDate, NaiveTime};
use org_model::{PlanningKind, RepeatKind, Repeater, Timestamp, Unit, Warning};
use ui_kit::calendar::{CalendarEvent, CalendarState};
use ui_kit::clock::{ClockEvent, ClockPick, ClockState, Mode};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Date,
    Time,
    Repeat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Planning(PlanningKind),
    Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Calendar(CalendarEvent),
    Clock(ClockEvent),
    Tab(Tab),
    NextTab(bool),
    EditEnd(bool),
    RemoveEnd,
    Planning(PlanningKind),
    Active(bool),
    Repeat(Option<(u32, Unit)>),
    RepeatKind(RepeatKind),
    Remind(Option<(u32, Unit)>),
    AllDay,
    Done,
    Escape,
    Outside,
    Remove,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Open,
    Close,
    Write(Option<Timestamp>),
}

#[derive(Clone, Debug)]
pub struct PickState {
    pub base: Timestamp,
    pub stamp: Timestamp,
    pub origin: Kind,
    pub kind: Kind,
    pub new: bool,
    pub end: bool,
    pub tab: Tab,
    pub calendar: CalendarState,
    pub clock: ClockState,
    pub drag: Option<super::days::Gesture>,
    pub taken: Vec<PlanningKind>,
}

fn nine() -> NaiveTime {
    NaiveTime::from_hms_opt(9, 0, 0).unwrap_or_default()
}

impl PickState {
    pub fn new(base: Timestamp, kind: Kind, new: bool, today: NaiveDate) -> Self {
        let day = date_of(&base).unwrap_or(today);
        let mut calendar = CalendarState::new(today);
        calendar.show(day);
        let mut s = Self {
            stamp: base.clone(),
            base,
            origin: kind,
            kind,
            new,
            end: false,
            tab: Tab::Date,
            calendar,
            clock: ClockState::new(nine()),
            drag: None,
            taken: Vec::new(),
        };
        s.show_time(false);
        s
    }

    pub fn taking(mut self, taken: Vec<PlanningKind>) -> Self {
        self.taken = taken;
        self
    }

    pub fn can_type(&self, to: PlanningKind) -> bool {
        !self.taken.contains(&to)
    }

    pub fn can_edit_end(&self) -> bool {
        match self.tab {
            Tab::Date => self.can_range(),
            Tab::Time => time_of(&self.stamp).is_some(),
            Tab::Repeat => false,
        }
    }

    fn shows(&self, a: &Action) -> bool {
        match a {
            Action::Calendar(_) => self.tab == Tab::Date,
            Action::Clock(_) | Action::AllDay => self.tab == Tab::Time,
            Action::Repeat(_) | Action::RepeatKind(_) | Action::Remind(_) => {
                self.tab == Tab::Repeat
            }
            Action::EditEnd(_) | Action::RemoveEnd => self.can_edit_end(),
            Action::Planning(to) => matches!(self.kind, Kind::Planning(_)) && self.can_type(*to),
            Action::Active(_) => self.kind == Kind::Text,
            _ => true,
        }
    }

    pub fn can_range(&self) -> bool {
        self.kind == Kind::Text && date_of(&self.stamp).is_some()
    }

    pub fn day(&self) -> Option<NaiveDate> {
        let start = date_of(&self.stamp);
        match self.end {
            true => end_date(&self.stamp).or(start),
            false => start,
        }
    }

    pub fn time(&self) -> Option<NaiveTime> {
        match self.end {
            true => end_time(&self.stamp),
            false => time_of(&self.stamp),
        }
    }

    pub fn allows_day(&self, d: NaiveDate) -> bool {
        allows_day(&self.stamp, &self.base, self.end, d)
    }

    pub fn allows_time(&self, h: NaiveTime) -> bool {
        allows_time(&self.stamp, &self.base, self.end, h)
    }

    pub fn warning(&self) -> Option<&'static str> {
        warning(
            &self.stamp,
            self.kind == Kind::Planning(PlanningKind::Deadline),
        )
    }

    pub fn apply(&mut self, a: &Action) -> Outcome {
        if !self.shows(a) {
            return Outcome::Open;
        }
        if let Some(out) = self.holding(a) {
            return out;
        }
        let before = (self.end, self.day());
        let out = match *a {
            Action::Calendar(e) => self.calendar_event(&e),
            Action::Clock(e) => self.clock_event(&e),
            Action::Tab(t) => {
                self.show_tab(t);
                Outcome::Open
            }
            Action::NextTab(forward) => {
                const ORDER: [Tab; 3] = [Tab::Date, Tab::Time, Tab::Repeat];
                let i = ORDER.iter().position(|t| *t == self.tab).unwrap_or(0);
                self.show_tab(ORDER[(i + if forward { 1 } else { 2 }) % 3]);
                Outcome::Open
            }
            Action::Done => self.done(),
            Action::AllDay => {
                if let Some(day) = self.without_times() {
                    self.stamp = day;
                    self.end = false;
                }
                Outcome::Open
            }
            Action::Escape | Action::Outside => Outcome::Close,
            Action::Remove => self.write(None),
            _ => {
                self.set(a);
                Outcome::Open
            }
        };
        if (self.end, self.day()) != before
            && let Some(day) = self.day()
        {
            self.calendar.show(day);
        }
        self.show_time(matches!(a, Action::Clock(_)));
        out
    }

    fn set(&mut self, a: &Action) {
        let dated = date_of(&self.stamp).is_some();
        if *a == Action::RemoveEnd
            && let Some(cut) = self.without_end()
        {
            self.stamp = cut;
            self.end = false;
        }
        let t = &mut self.stamp;
        match *a {
            Action::EditEnd(end) => self.end = end,
            // A diary date stays active: Org reads no inactive one.
            Action::Planning(to) => {
                if let Kind::Planning(_) = self.kind {
                    self.kind = Kind::Planning(to);
                    t.active = to != PlanningKind::Closed || !dated;
                }
            }
            Action::Active(active) if self.kind == Kind::Text => t.active = active || !dated,
            Action::Repeat(every) if dated => {
                t.repeater = every.map(|(value, unit)| Repeater {
                    kind: t.repeater.map_or(RepeatKind::Cumulate, |r| r.kind),
                    value,
                    unit,
                    deadline: None,
                })
            }
            Action::RepeatKind(kind) => {
                if let Some(r) = &mut t.repeater {
                    r.kind = kind;
                }
            }
            Action::Remind(before) if dated => {
                t.warning = before.map(|(value, unit)| Warning {
                    first_only: false,
                    value,
                    unit,
                })
            }
            _ => {}
        }
    }

    pub fn without_end(&self) -> Option<Timestamp> {
        let cut = match self.tab {
            Tab::Time => with_end_time(&self.stamp, None),
            _ => with_end_date(&self.stamp, None),
        };
        limits::fits(&cut, &self.base).then_some(cut)
    }

    pub fn without_times(&self) -> Option<Timestamp> {
        let day = all_day(&self.stamp);
        limits::fits(&day, &self.base).then_some(day)
    }

    fn show_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.end = false;
        if tab == Tab::Time {
            self.clock.set_mode(Mode::Hour);
        }
    }

    fn show_time(&mut self, typing: bool) {
        match self.time() {
            Some(t) if self.clock.time() == t && self.clock.is_chosen() => {}
            Some(t) if typing => self.clock.show(t),
            Some(t) => self.clock.set_time(t),
            None => self.clock.suggest(match (self.end, time_of(&self.stamp)) {
                (true, Some(start)) => start + chrono::TimeDelta::hours(1),
                _ => nine(),
            }),
        }
    }

    pub(super) fn done(&self) -> Outcome {
        self.write(Some(self.stamp.clone()))
    }

    pub fn unchanged(&self, stamp: &Timestamp) -> bool {
        !self.new && self.kind == self.origin && *stamp == self.base
    }

    fn write(&self, stamp: Option<Timestamp>) -> Outcome {
        match stamp {
            Some(s) if self.unchanged(&s) => Outcome::Close,
            None if self.new => Outcome::Close,
            s => Outcome::Write(s),
        }
    }

    fn clock_event(&mut self, e: &ClockEvent) -> Outcome {
        let Some(pick) = self.clock.apply(e) else {
            return Outcome::Open;
        };
        let (ClockPick::Changed(h) | ClockPick::Done(h)) = pick;
        if let Some(h) = limits::clamp(&self.stamp, &self.base, self.end, h) {
            self.stamp = limits::with_hour(&self.stamp, self.end, h);
        }
        match pick {
            ClockPick::Done(_) => self.done(),
            ClockPick::Changed(_) => Outcome::Open,
        }
    }
}
