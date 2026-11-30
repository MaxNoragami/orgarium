//! The date picker as one plain state and one function, [`PickState::apply`],
//! that applies an action to it. Every rule of the picker is here or in
//! `limits.rs`; the card only draws the state and sends actions.
use super::limits::{self, allows_day, allows_time};
use super::stamp::*;
use chrono::{NaiveDate, NaiveTime};
use org_model::{PlanningKind, RepeatKind, Repeater, Timestamp, Unit, Warning};
use ui_kit::calendar::{CalendarEvent, CalendarState, CalendarView, Nav};
use ui_kit::clock::{ClockEvent, ClockPick, ClockState, Mode};

/// Which tab of the picker shows: the calendar, the clock, or repeat and
/// reminder options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Date,
    Time,
    Repeat,
}

/// The type of the date: a heading's planning item, or a date in text,
/// whose type (active or inactive) is in the stamp itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Planning(PlanningKind),
    Text,
}

/// What a person does in the picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Calendar(CalendarEvent),
    Clock(ClockEvent),
    Tab(Tab),
    /// Tab or Shift+Tab: the next or previous tab.
    NextTab(bool),
    /// Edit the start, or the end.
    EditEnd(bool),
    /// Drop the end on the current tab: the end date, or the end time.
    RemoveEnd,
    Planning(PlanningKind),
    Active(bool),
    Repeat(Option<(u32, Unit)>),
    RepeatKind(RepeatKind),
    Remind(Option<(u32, Unit)>),
    /// Write the date with no time of day.
    AllDay,
    /// The Done button, or Enter on the card.
    Done,
    Escape,
    /// A press outside the card.
    Outside,
    /// Take the date out.
    Remove,
}

/// What the page does after an action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The picker stays open.
    Open,
    /// Close and leave the text exactly as written.
    Close,
    /// Close and write this date, or take it out.
    Write(Option<Timestamp>),
}

#[derive(Clone, Debug)]
pub struct PickState {
    /// The date as it was opened.
    pub base: Timestamp,
    /// The date as edited so far.
    pub stamp: Timestamp,
    /// The type as it was opened, and as chosen.
    pub origin: Kind,
    pub kind: Kind,
    /// A date not yet in the text: written on Done even as suggested.
    pub new: bool,
    /// Editing the end rather than the start.
    pub end: bool,
    pub tab: Tab,
    pub calendar: CalendarState,
    pub clock: ClockState,
    /// A press on a day and the day the pointer is on now.
    pub drag: Option<(NaiveDate, NaiveDate)>,
    /// Planning types the heading's other items already have.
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

    /// The heading's other items have these planning types.
    pub fn taking(mut self, taken: Vec<PlanningKind>) -> Self {
        self.taken = taken;
        self
    }

    /// Can the date become this planning type? Not one another item has.
    pub fn can_type(&self, to: PlanningKind) -> bool {
        !self.taken.contains(&to)
    }

    /// Can the end on the current tab be edited: an end date where the
    /// date can range, an end time once there is a start time.
    pub fn can_edit_end(&self) -> bool {
        match self.tab {
            Tab::Date => self.can_range(),
            Tab::Time => time_of(&self.stamp).is_some(),
            Tab::Repeat => false,
        }
    }

    /// Does the current tab show the control that sends `a`? An action
    /// from a control not shown changes nothing.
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

    /// Can the date have an end date? A heading's planning date is one day.
    pub fn can_range(&self) -> bool {
        self.kind == Kind::Text && date_of(&self.stamp).is_some()
    }

    /// The day of the end being edited.
    pub fn day(&self) -> Option<NaiveDate> {
        let start = date_of(&self.stamp);
        match self.end {
            true => end_date(&self.stamp).or(start),
            false => start,
        }
    }

    /// The time of the end being edited.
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

    /// What looks wrong with the date, in a few words.
    pub fn warning(&self) -> Option<&'static str> {
        warning(
            &self.stamp,
            self.kind == Kind::Planning(PlanningKind::Deadline),
        )
    }

    /// The days drawn as one band: a drag, or while the end is edited, from
    /// the start to the day under the pointer (or the cursor) if the end
    /// can take it; otherwise the range.
    pub fn band(&self) -> Option<(NaiveDate, NaiveDate)> {
        if let Some((a, b)) = self.drag.filter(|(a, b)| a != b) {
            return Some((a.min(b), a.max(b)));
        }
        let start = date_of(&self.stamp)?;
        if self.end {
            let to = self.calendar.hovered().unwrap_or(self.calendar.cursor());
            if to >= start && self.allows_day(to) {
                return Some((start, to));
            }
        }
        end_date(&self.stamp).map(|e| (start, e))
    }

    /// The days drawn as picked: the ends of the band, or the edited day.
    pub fn marks(&self) -> Vec<NaiveDate> {
        match self.band() {
            Some((a, b)) => vec![a, b],
            None => self.day().into_iter().collect(),
        }
    }

    /// Apply `a`, and say what the page does next.
    pub fn apply(&mut self, a: &Action) -> Outcome {
        if !self.shows(a) {
            return Outcome::Open;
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

    /// The actions that change the stamp's type, end or options.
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

    /// The date without its end on the current tab, the end date or the
    /// end time, if that leaves it in order.
    pub fn without_end(&self) -> Option<Timestamp> {
        let cut = match self.tab {
            Tab::Time => with_end_time(&self.stamp, None),
            _ => with_end_date(&self.stamp, None),
        };
        limits::fits(&cut, &self.base).then_some(cut)
    }

    /// The date with no time at either end, if that leaves it in order.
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

    /// Show the edited end's time on the clock; unset, suggest one in
    /// grey: nine, or an hour after the start for an end.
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

    /// Done or Enter: write the date as it stands.
    fn done(&self) -> Outcome {
        self.write(Some(self.stamp.clone()))
    }

    /// Would writing `stamp` leave the text as it was?
    pub fn unchanged(&self, stamp: &Timestamp) -> bool {
        !self.new && self.kind == self.origin && *stamp == self.base
    }

    /// Write `stamp`, unless that leaves the text as it was.
    fn write(&self, stamp: Option<Timestamp>) -> Outcome {
        match stamp {
            Some(s) if self.unchanged(&s) => Outcome::Close,
            None if self.new => Outcome::Close,
            s => Outcome::Write(s),
        }
    }

    fn calendar_event(&mut self, e: &CalendarEvent) -> Outcome {
        let days = self.calendar.view() == CalendarView::Day;
        let picked = self.calendar.apply(e);
        match *e {
            CalendarEvent::Press(d) => self.drag = Some((d, d)),
            CalendarEvent::Drag(d) => {
                if let Some(drag) = &mut self.drag {
                    drag.1 = d;
                }
            }
            CalendarEvent::Release(at) => {
                if let Some((a, b)) = self.drag.take() {
                    let b = at.unwrap_or(b);
                    match a != b && self.can_range() {
                        true => self.pick_range(a.min(b), a.max(b)),
                        false => {
                            self.pick_day(b);
                        }
                    }
                }
            }
            CalendarEvent::Key(Nav::Pick, _) => {
                if let Some(d) = picked
                    && self.pick_day(d)
                {
                    return self.done();
                }
            }
            CalendarEvent::Activate(d) => {
                self.pick_day(d);
            }
            CalendarEvent::Key(nav, true) if days && self.can_range() => self.extend(nav),
            _ => {}
        }
        Outcome::Open
    }

    /// A day picked: the end while it is edited, else the start. The next
    /// day picked is the start, and the keyboard cursor goes to it.
    fn pick_day(&mut self, d: NaiveDate) -> bool {
        if !self.allows_day(d) {
            return false;
        }
        self.stamp = limits::with_day(&self.stamp, self.end, d);
        self.edit_start();
        true
    }

    fn edit_start(&mut self) {
        self.end = false;
        if let Some(start) = date_of(&self.stamp) {
            self.calendar.show(start);
        }
    }

    /// A drag from `a` to the later day `b`: the date runs from one to the
    /// other, each end keeping its time.
    fn pick_range(&mut self, a: NaiveDate, b: NaiveDate) {
        self.stamp = with_end_date(&with_date(&self.stamp, a), Some(b));
        self.edit_start();
    }

    /// Shift with an arrow: the end moves by the arrow's step, from the
    /// start if there is no end. Back on the start's day the date is one
    /// day again; it never goes before the start.
    fn extend(&mut self, nav: Nav) {
        let Some(start) = date_of(&self.stamp) else {
            return;
        };
        let last = end_date(&self.stamp);
        let to = self.calendar.step(last.unwrap_or(start), nav);
        match to {
            Some(to) if to > start => self.stamp = with_end_date(&self.stamp, Some(to)),
            Some(to) if to == start && last.is_some() => {
                self.stamp = with_end_date(&self.stamp, None)
            }
            _ => {}
        }
        // The keys edit the end while there is one, else the start again.
        self.end = end_date(&self.stamp).is_some();
        self.calendar.show(end_date(&self.stamp).unwrap_or(start));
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
