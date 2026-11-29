//! The date picker: tabs for the date (a calendar), the time (a clock
//! face) and repeat and reminder options. Every control edits one stamp;
//! Done or Enter writes it. Typed dates belong in the text itself.
use crate::stamp::*;
use chrono::{NaiveDate, NaiveTime};
use gpui::{AppContext, Context, Entity, FocusHandle, Pixels, Point, Subscription, Window, px};
use org_model::{PlanningKind, Timestamp};
use ui_kit::calendar::{CalendarState, Date};
use ui_kit::clock::ClockState;

/// What the picker edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickTarget {
    /// A stamp of a heading's planning line; set or added on apply.
    Planning { heading: usize, kind: PlanningKind },
    /// A timestamp's byte offsets on the source-first page.
    Source { start: usize, end: usize },
}

/// Which tab of the picker shows: the calendar, the clock, or repeat
/// and reminder options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Date,
    Time,
    Repeat,
}

pub struct Picker {
    pub target: PickTarget,
    /// What the picker was opened on; the target's kind may change.
    pub origin: PickTarget,
    /// Editing the end of a range rather than its start.
    pub end: bool,
    /// The stamp as edited so far.
    pub stamp: Timestamp,
    /// The stamp as it was when the picker opened.
    pub base: Timestamp,
    pub step: Step,
    pub(crate) calendar: Entity<CalendarState>,
    pub(crate) clock: Entity<ClockState>,
    /// The card itself, for the keyboard on the repeat tab.
    pub(crate) focus: FocusHandle,
    _subs: Vec<Subscription>,
}

pub fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

impl Picker {
    /// Would writing `stamp` leave the date as it was? Then the text stays
    /// exactly as written.
    pub fn unchanged(&self, stamp: &Option<Timestamp>) -> bool {
        self.target == self.origin && stamp.as_ref() == Some(&self.base)
    }

    /// What looks wrong with the stamp, in a few words.
    pub fn warning(&self) -> Option<&'static str> {
        let deadline = PlanningKind::Deadline;
        let due = matches!(self.target, PickTarget::Planning { kind, .. } if kind == deadline);
        warning(&self.stamp, due)
    }

    /// The warning as one quiet line in the card.
    pub(crate) fn warning_line(&self) -> Option<gpui::Div> {
        use gpui::{ParentElement, Styled};
        let color = crate::style::warn();
        let line = gpui::div().text_size(px(12.)).text_color(color);
        self.warning().map(|text| line.child(text))
    }

    /// Show the stamp in the calendar and the clock: the start, or the
    /// end while editing it, with a date range as a span.
    pub(crate) fn sync(&self, cx: &mut gpui::App) {
        let t = &self.stamp;
        let start = date_of(t);
        let day = if self.end {
            end_date(t).or(start)
        } else {
            start
        };
        self.bounds(cx);
        self.calendar.update(cx, |c, cx| {
            if let Some(day) = day
                && c.date().start() != Some(day)
            {
                c.set_date(Date::Single(Some(day)));
            }
            cx.notify();
        });
        let time = if self.end { end_time(t) } else { time_of(t) };
        // Unset, the clock suggests a time in grey: nine, or an hour
        // after the start for an end.
        let nine = NaiveTime::from_hms_opt(9, 0, 0).unwrap();
        let suggestion = match (self.end, time_of(t)) {
            (true, Some(start)) => start + chrono::TimeDelta::hours(1),
            _ => nine,
        };
        self.clock.update(cx, |c, cx| match time {
            Some(time) if c.time() != time || !c.is_chosen() => c.set_time(time, cx),
            Some(_) => {}
            None => c.suggest(suggestion, cx),
        });
    }

    /// How far the start or end may go, the span, and the range's start
    /// while its end is picked; the shown month stays.
    pub(crate) fn bounds(&self, cx: &mut gpui::App) {
        let t = &self.stamp;
        let start = date_of(t);
        let l = crate::picker_limits::limits(t, self.end);
        let (day, time) = crate::picker_limits::keeps(t, &self.base, self.end);
        self.clock.update(cx, |c, _| {
            c.set_limits(l.times.0, l.times.1);
            c.also_allow(time);
        });
        self.calendar.update(cx, |c, cx| {
            c.set_limits(l.days.0, l.days.1);
            c.also_allow(day);
            c.set_span(start.zip(end_date(t)));
            c.set_anchor(start.filter(|_| self.end));
            cx.notify();
        });
    }
}

pub(crate) trait PickerHost: Sized + 'static {
    fn picker(&self) -> &Option<Picker>;
    fn picker_mut(&mut self) -> &mut Option<Picker>;
    fn picker_anchor(&self) -> Option<Point<Pixels>>;
    fn dismiss_picker(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn apply_date(&mut self, stamp: Option<Timestamp>, window: &mut Window, cx: &mut Context<Self>);

    fn open_picker(
        &mut self,
        target: PickTarget,
        base: Timestamp,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let day = date_of(&base).unwrap_or_else(today);
        let calendar = cx.new(|cx| {
            let mut c = CalendarState::new(cx);
            c.set_date(Date::Single(Some(day)));
            c
        });
        let nine = NaiveTime::from_hms_opt(9, 0, 0).unwrap();
        let clock = cx.new(|cx| {
            let mut c = ClockState::new(nine, cx);
            match time_of(&base) {
                Some(t) => c.set_time(t, cx),
                None => c.suggest(nine, cx),
            }
            c
        });
        let subs = crate::picker_events::subscribe(&calendar, &clock, window, cx);
        let focus = calendar.read(cx).focus_handle.clone();
        window.defer(cx, move |window, cx| window.focus(&focus, cx));
        let picker = self.picker_mut().insert(Picker {
            target,
            origin: target,
            end: false,
            stamp: base.clone(),
            base,
            step: Step::Date,
            focus: cx.focus_handle(),
            calendar,
            clock,
            _subs: subs,
        });
        picker.sync(cx);
        cx.notify();
    }

    /// Edit the stamp and show it in the calendar and the clock.
    fn set_stamp(&mut self, stamp: Timestamp, cx: &mut Context<Self>) {
        let Some(p) = self.picker_mut().as_mut() else {
            return;
        };
        p.stamp = stamp;
        p.sync(cx);
        cx.notify();
    }

    /// Edit the start or end of the date or time range.
    fn edit_end(&mut self, end: bool, cx: &mut Context<Self>) {
        let Some(p) = self.picker_mut().as_mut() else {
            return;
        };
        if end && p.step == Step::Time && time_of(&p.stamp).is_none() {
            return;
        }
        p.end = end;
        p.sync(cx);
        cx.notify();
    }

    /// Drop the end of the range on the current tab.
    fn clear_end(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.picker_mut().as_mut() else {
            return;
        };
        p.stamp = match p.step {
            Step::Time => with_end_time(&p.stamp, None),
            _ => with_end_date(&p.stamp, None),
        };
        p.end = false;
        p.sync(cx);
        cx.notify();
    }

    /// Change the kind of planning item.
    fn set_kind(&mut self, to: PlanningKind, cx: &mut Context<Self>) {
        if let Some(Picker {
            target: PickTarget::Planning { kind, .. },
            stamp,
            ..
        }) = self.picker_mut().as_mut()
        {
            *kind = to;
            stamp.active = to != PlanningKind::Closed;
            cx.notify();
        }
    }

    /// Tab and Shift+Tab: the next or previous tab of the picker.
    fn cycle_step(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.picker().as_ref() else {
            return;
        };
        const ORDER: [Step; 3] = [Step::Date, Step::Time, Step::Repeat];
        let i = ORDER.iter().position(|s| *s == p.step).unwrap_or(0);
        let next = if forward { (i + 1) % 3 } else { (i + 2) % 3 };
        self.show_step(ORDER[next], window, cx);
    }

    /// Show a tab of the picker and give it the keyboard.
    fn show_step(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.picker_mut().as_mut() else {
            return;
        };
        p.step = step;
        p.end = false;
        p.sync(cx);
        if step == Step::Time {
            p.clock
                .update(cx, |c, cx| c.set_mode(ui_kit::clock::Mode::Hour, cx));
        }
        self.focus_step(window, cx);
        cx.notify();
    }

    /// Give the keyboard to the tab's control.
    fn focus_step(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.picker().as_ref() else {
            return;
        };
        let focus = match p.step {
            Step::Date => p.calendar.read(cx).focus_handle.clone(),
            Step::Time => p.clock.read(cx).focus_handle.clone(),
            Step::Repeat => p.focus.clone(),
        };
        window.focus(&focus, cx);
    }
}
