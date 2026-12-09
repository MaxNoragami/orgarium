use super::limits::{self, allows_day};
use super::stamp::*;
use super::{Action, Outcome, PickState};
use chrono::NaiveDate;
use org_model::Timestamp;
use ui_kit::calendar::{CalendarEvent, CalendarView, Nav};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gesture {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub end: Option<bool>,
    pub moved: bool,
}

impl PickState {
    fn range(&self) -> Option<(NaiveDate, NaiveDate)> {
        date_of(&self.stamp)
            .zip(end_date(&self.stamp))
            .filter(|_| self.can_range())
    }

    pub fn grips(&self) -> Vec<NaiveDate> {
        let one_day = end_time(&self.stamp).is_some() && self.can_range();
        match (self.range(), date_of(&self.stamp)) {
            (Some((a, b)), _) => vec![a, b],
            (None, Some(a)) if one_day => vec![a, a],
            _ => Vec::new(),
        }
    }

    fn end_at(&self, d: NaiveDate) -> Option<bool> {
        match self.grips()[..] {
            [_, b] if d == b => Some(true),
            [a, _] if d == a => Some(false),
            _ => None,
        }
    }

    pub fn grabbed(&self) -> Option<bool> {
        self.drag?.end
    }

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

    fn clicked_end(&self, d: NaiveDate) -> bool {
        match self.range() {
            Some((a, b)) => (d - b).num_days().abs() <= (d - a).num_days().abs(),
            None => self.end,
        }
    }

    fn click_end(&self, d: NaiveDate) -> Option<bool> {
        let first = self.clicked_end(d);
        let ends = match self.range() {
            None => vec![first],
            Some(_) => vec![first, !first],
        };
        let takes = |end: &bool| allows_day(&self.stamp, &self.base, *end, d);
        ends.into_iter().find(takes)
    }

    pub fn takes(&self, d: NaiveDate, keyboard: bool) -> bool {
        match self.drag.and_then(|g| g.end.map(|end| (end, g.from))) {
            Some((_, from)) if d == from => true,
            Some((end, _)) => self.dropped(end, d).is_some(),
            None if keyboard => self.allows_day(d),
            None => self.click_end(d).is_some(),
        }
    }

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

    fn pick_day(&mut self, d: NaiveDate) -> bool {
        if !self.allows_day(d) {
            return false;
        }
        self.stamp = limits::with_day(&self.stamp, self.end, d);
        true
    }

    fn click(&mut self, d: NaiveDate) {
        if let Some(end) = self.click_end(d) {
            self.stamp = limits::with_day(&self.stamp, end, d);
            self.end = end;
            self.calendar.show(d);
        }
    }

    fn drop_end(&mut self, end: bool, d: NaiveDate) {
        if let Some((t, now_end)) = self.dropped(end, d) {
            self.stamp = t;
            self.end = now_end;
            self.calendar.show(d);
        }
    }

    fn pick_range(&mut self, a: NaiveDate, b: NaiveDate) {
        self.stamp = with_end_date(&with_date(&self.stamp, a), Some(b));
        self.end = false;
        self.calendar.show(a);
    }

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
        self.end = end_date(&self.stamp).is_some();
        self.calendar.show(end_date(&self.stamp).unwrap_or(start));
    }
}
