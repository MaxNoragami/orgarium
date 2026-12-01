//! Picking days in the calendar: a click, a drag that sets both ends, a
//! drag that holds one end of a range, and Shift with the arrows. The
//! rules are in docs/editing.org, "Date picker".
use super::limits::{self, allows_day};
use super::stamp::*;
use super::{Action, Outcome, PickState};
use chrono::NaiveDate;
use org_model::Timestamp;
use ui_kit::calendar::{CalendarEvent, CalendarView, Nav};

/// A press on a day, from the button going down to its release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gesture {
    /// The day pressed, and the day the pointer is on now.
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// The end of the range the press holds, read when the button went down.
    pub end: Option<bool>,
    /// Whether the pointer left the press, or the month turned under it:
    /// a drag, not a click.
    pub moved: bool,
}

impl PickState {
    /// The start and end days of a range over days.
    fn range(&self) -> Option<(NaiveDate, NaiveDate)> {
        date_of(&self.stamp)
            .zip(end_date(&self.stamp))
            .filter(|_| self.can_range())
    }

    /// The ends a press grabs: the start and the end day of a range. A
    /// time range on one day, such as 10:00-11:00, has its day as both.
    pub fn grips(&self) -> Vec<NaiveDate> {
        let one_day = end_time(&self.stamp).is_some() && self.can_range();
        match (self.range(), date_of(&self.stamp)) {
            (Some((a, b)), _) => vec![a, b],
            (None, Some(a)) if one_day => vec![a, a],
            _ => Vec::new(),
        }
    }

    /// The end of the range a press on `d` holds: the end if both are on
    /// that day.
    fn end_at(&self, d: NaiveDate) -> Option<bool> {
        match self.grips()[..] {
            [_, b] if d == b => Some(true),
            [a, _] if d == a => Some(false),
            _ => None,
        }
    }

    /// The end the press holds, as read when the button went down.
    pub fn grabbed(&self) -> Option<bool> {
        self.drag?.end
    }

    /// While a press is held, only a drag, the release, and Page Up or
    /// Page Down go to it. Any other key does nothing; Escape, a cancel, a
    /// move with the button up, and every other action end the press.
    /// Returns the outcome when the action stops here.
    pub(super) fn holding(&mut self, a: &Action) -> Option<Outcome> {
        self.drag?;
        let turn = |n| matches!(n, Nav::PageUp | Nav::PageDown);
        match *a {
            Action::Calendar(CalendarEvent::Drag(_) | CalendarEvent::Release(_)) => None,
            Action::Calendar(CalendarEvent::Key(n, false)) if turn(n) => None,
            Action::Calendar(CalendarEvent::Key(..)) => Some(Outcome::Open),
            Action::Escape | Action::Calendar(CalendarEvent::Cancel) => {
                self.drag = None;
                Some(Outcome::Open)
            }
            _ => {
                self.drag = None;
                None
            }
        }
    }

    /// The date with the held end dropped on `d`, and whether the dropped
    /// day is now the end. Past the other end the ends swap, so the date
    /// stays in order, each end keeping its time.
    pub fn dropped(&self, end: bool, d: NaiveDate) -> Option<(Timestamp, bool)> {
        let [a, b] = self.grips()[..] else {
            return None;
        };
        let other = if end { a } else { b };
        if (end && d < other) || (!end && d > other) {
            let (from, to) = (d.min(other), d.max(other));
            let t = with_end_date(&with_date(&self.stamp, from), Some(to));
            return Some((t, !end));
        }
        allows_day(&self.stamp, &self.base, end, d)
            .then(|| (limits::with_day(&self.stamp, end, d), end))
    }

    /// The end a click on `d` moves: with a range over days, the nearer
    /// end, the end when both are as near; else the edited end, so a time
    /// range on one day moves as one day.
    fn clicked_end(&self, d: NaiveDate) -> bool {
        match self.range() {
            Some((a, b)) => (d - b).num_days().abs() <= (d - a).num_days().abs(),
            None => self.end,
        }
    }

    /// The end a click on `d` moves, if one can take it: the other end
    /// takes it if the nearer one cannot.
    fn click_end(&self, d: NaiveDate) -> Option<bool> {
        let first = self.clicked_end(d);
        let ends = match self.range() {
            None => vec![first],
            Some(_) => vec![first, !first],
        };
        let takes = |end: &bool| allows_day(&self.stamp, &self.base, *end, d);
        ends.into_iter().find(takes)
    }

    /// Can the next pick take `d`: a drop while an end is held, where the
    /// day pressed takes it by staying as it is; else a click, or with the
    /// keyboard in use, Enter on the edited end.
    pub fn takes(&self, d: NaiveDate, keyboard: bool) -> bool {
        match self.drag.and_then(|g| g.end.map(|end| (end, g.from))) {
            Some((_, from)) if d == from => true,
            Some((end, _)) => self.dropped(end, d).is_some(),
            None if keyboard => self.allows_day(d),
            None => self.click_end(d).is_some(),
        }
    }

    /// The days drawn as one band: a drag, or while the end is added (or
    /// edited with the keys), from the start to the day under the pointer
    /// (or the cursor) if the end can take it; otherwise the range.
    pub fn band(&self) -> Option<(NaiveDate, NaiveDate)> {
        if let Some(Gesture {
            from: a,
            to: b,
            end,
            moved: true,
        }) = self.drag.filter(|g| g.from != g.to)
        {
            match end {
                None => return Some((a.min(b), a.max(b))),
                Some(end) => {
                    if let Some((t, _)) = self.dropped(end, b) {
                        return date_of(&t).zip(end_date(&t));
                    }
                }
            }
        }
        let start = date_of(&self.stamp)?;
        let last = end_date(&self.stamp);
        let to = match self.calendar.hovered() {
            Some(h) if last.is_none() => Some(h),
            Some(_) => None,
            None => Some(self.calendar.cursor()),
        };
        if self.end
            && let Some(to) = to.filter(|to| *to >= start && self.allows_day(*to))
        {
            return Some((start, to));
        }
        last.map(|e| (start, e))
    }

    /// The days drawn as picked: the ends of the band, or the edited day.
    pub fn marks(&self) -> Vec<NaiveDate> {
        match self.band() {
            Some((a, b)) => vec![a, b],
            None => self.day().into_iter().collect(),
        }
    }

    pub(super) fn calendar_event(&mut self, e: &CalendarEvent) -> Outcome {
        let days = self.calendar.view() == CalendarView::Day;
        let picked = self.calendar.apply(e);
        match *e {
            CalendarEvent::Press(d) => {
                self.drag = Some(Gesture {
                    from: d,
                    to: d,
                    end: self.end_at(d),
                    moved: false,
                })
            }
            CalendarEvent::Drag(d) => {
                if let Some(g) = &mut self.drag {
                    (g.to, g.moved) = (d, true);
                }
            }
            CalendarEvent::Release(at) => {
                if let Some(g) = self.drag.take() {
                    self.release(g, at);
                }
            }
            CalendarEvent::Key(Nav::PageUp | Nav::PageDown, false) if self.drag.is_some() => {
                if let Some(g) = &mut self.drag {
                    g.moved = true;
                }
            }
            CalendarEvent::Key(Nav::Pick, _) => {
                if let Some(d) = picked
                    && self.pick_day(d)
                {
                    return self.done();
                }
            }
            CalendarEvent::Activate(d) => self.click(d),
            CalendarEvent::Key(nav, true) if days && self.can_range() => self.extend(nav),
            _ => {}
        }
        Outcome::Open
    }

    /// The press `g` let go on `at`: a press that never moved is a click
    /// on its day. A drag let go off the days, or back on its own day,
    /// changes nothing.
    fn release(&mut self, g: Gesture, at: Option<NaiveDate>) {
        if !g.moved {
            return self.click(g.from);
        }
        let Some(b) = at.filter(|b| *b != g.from) else {
            return;
        };
        match g.end {
            Some(end) => self.drop_end(end, b),
            None if self.can_range() => self.pick_range(g.from.min(b), g.from.max(b)),
            None => self.click(b),
        }
    }

    /// Enter on a day: the edited end takes it.
    fn pick_day(&mut self, d: NaiveDate) -> bool {
        if !self.allows_day(d) {
            return false;
        }
        self.stamp = limits::with_day(&self.stamp, self.end, d);
        true
    }

    /// A click on `d`: the end it moves takes the day. The keys go on with
    /// that end, and the keyboard cursor goes to it.
    fn click(&mut self, d: NaiveDate) {
        if let Some(end) = self.click_end(d) {
            self.stamp = limits::with_day(&self.stamp, end, d);
            self.end = end;
            self.calendar.show(d);
        }
    }

    /// A held end let go on `d`: the keys go on with the end on that day.
    fn drop_end(&mut self, end: bool, d: NaiveDate) {
        if let Some((t, now_end)) = self.dropped(end, d) {
            self.stamp = t;
            self.end = now_end;
            self.calendar.show(d);
        }
    }

    /// A drag from `a` to the later day `b`: the date runs from one to the
    /// other, each end keeping its time. The keys go on with the start.
    fn pick_range(&mut self, a: NaiveDate, b: NaiveDate) {
        self.stamp = with_end_date(&with_date(&self.stamp, a), Some(b));
        self.end = false;
        self.calendar.show(a);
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
}
