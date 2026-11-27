//! The date picker: tabs for the date (a calendar), the time (a clock
//! face) and repeat and reminder options. Every control edits one stamp;
//! Done or Enter writes it. Typed dates belong in the text itself.
use crate::stamp::*;
use crate::view::PageView;
use chrono::{NaiveDate, NaiveTime};
use folio_doc::{Moment, PlanningKind, Timestamp, When};
use folio_edit::Pos;
use folio_kit::calendar::{CalendarEvent, CalendarState, Date};
use folio_kit::clock::{ClockEvent, ClockState};
use gpui::{AppContext, Context, Entity, FocusHandle, Subscription, Window};

/// What the picker edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickTarget {
    /// A stamp of a heading's planning line; set or added on apply.
    Planning { heading: usize, kind: PlanningKind },
    /// A timestamp in text, at a model offset.
    Atom { block: usize, at: usize },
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
    /// The type dropdown is open.
    pub kind_open: bool,
    /// The date was put in by Alt+. just now: closing without Done takes
    /// it out again.
    pub fresh: bool,
    /// The stamp as edited so far.
    pub stamp: Timestamp,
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
    /// Show the stamp in the calendar and the clock: the start, or the
    /// end while editing it, with a date range as a span.
    fn sync(&self, cx: &mut gpui::App) {
        let t = &self.stamp;
        let start = date_of(t);
        let day = if self.end {
            end_date(t).or(start)
        } else {
            start
        };
        let span = start.zip(end_date(t));
        // Start and end move on their own; each may only go as far as the
        // other: the end after the start, the start before the end.
        let one_day = chrono::Days::new(1);
        let (lo, hi) = if self.end {
            (start.and_then(|d| d.checked_add_days(one_day)), None)
        } else {
            (None, end_date(t).and_then(|d| d.checked_sub_days(one_day)))
        };
        let same_day = end_date(t).is_none();
        let minute = chrono::TimeDelta::minutes(1);
        let (tlo, thi) = match (self.end, time_of(t), end_time(t)) {
            (true, Some(start), _) if same_day => (Some(start + minute), None),
            (false, _, Some(until)) if same_day => (None, Some(until - minute)),
            _ => (None, None),
        };
        self.clock.update(cx, |c, _| c.set_limits(tlo, thi));
        self.calendar.update(cx, |c, cx| {
            c.set_limits(lo, hi);
            if let Some(day) = day
                && c.date().start() != Some(day)
            {
                c.set_date(Date::Single(Some(day)));
            }
            c.set_span(span);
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
}

impl PageView {
    /// Open the picker on item `item` of the planning line at `block`.
    pub(crate) fn pick_date(
        &mut self,
        block: usize,
        item: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(heading) = self.editor.heading_of(block) else {
            return;
        };
        let Some(it) = self
            .editor
            .planning(heading)
            .and_then(|p| p.items.get(item))
        else {
            return;
        };
        let (kind, base) = (it.kind, it.stamp.clone());
        self.open_picker(PickTarget::Planning { heading, kind }, base, window, cx);
    }

    /// Alt+S / Alt+D: on a heading, schedule it or give it a deadline;
    /// in text, insert a date at the caret.
    pub(crate) fn pick_planning(
        &mut self,
        kind: PlanningKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // On a heading's own line, its planning; in the text below it, a
        // date right where the caret is.
        let here = self.editor.sel.head.block;
        let on_heading = matches!(
            self.editor.doc.blocks.get(here).map(|b| &b.kind),
            Some(folio_doc::BlockKind::Heading(_))
        );
        if !on_heading {
            return self.insert_date(window, cx);
        }
        let Some(heading) = self.editor.heading_of(here) else {
            return;
        };
        let existing = self
            .editor
            .planning(heading)
            .and_then(|p| p.items.iter().find(|it| it.kind == kind))
            .map(|it| it.stamp.clone());
        let base = existing.unwrap_or_else(|| new_stamp(kind != PlanningKind::Closed));
        self.open_picker(PickTarget::Planning { heading, kind }, base, window, cx);
    }

    /// Alt+.: insert today's date at the caret and open the picker on it.
    pub(crate) fn insert_date(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.editor.version;
        let at = self.editor.insert_timestamp(new_stamp(true));
        self.changed(before, false, cx);
        let target = PickTarget::Atom {
            block: at.block,
            at: at.offset,
        };
        self.open_picker(target, new_stamp(true), window, cx);
        if let Some(p) = self.picker.as_mut() {
            p.fresh = true;
        }
    }

    /// Close the picker without writing: Escape or a press outside. A
    /// date it put in just now goes again.
    pub(crate) fn cancel_picker(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(p) = self.picker.take() else {
            return false;
        };
        if let (true, PickTarget::Atom { block, at }) = (p.fresh, p.target) {
            let before = self.editor.version;
            self.editor.remove_atom(block, at);
            self.changed(before, false, cx);
        }
        true
    }

    /// Open the picker on the timestamp in text at `at`.
    pub(crate) fn pick_atom(&mut self, pos: Pos, window: &mut Window, cx: &mut Context<Self>) {
        let r = self.editor.rich(pos.block);
        let found = r
            .atom_offsets()
            .zip(&r.atoms)
            .find(|(o, _)| *o == pos.offset);
        let Some((_, atom)) = found else { return };
        let folio_doc::AtomKind::Timestamp(t) = &atom.kind else {
            return;
        };
        let target = PickTarget::Atom {
            block: pos.block,
            at: pos.offset,
        };
        self.open_picker(target, t.clone(), window, cx);
    }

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
        let subs = vec![
            cx.subscribe_in(&calendar, window, |page, _, event, window, cx| {
                let (CalendarEvent::Selected(date) | CalendarEvent::Confirmed(date)) = event;
                let (Some(p), Some(day)) = (page.picker.as_ref(), date.start()) else {
                    return;
                };
                // A click stays on the calendar: the time is a tab away,
                // and a date alone is often all a note needs. Enter is done.
                let stamp = match end_date(&p.stamp).or(date_of(&p.stamp)) {
                    Some(start) if p.end && day > date_of(&p.stamp).unwrap_or(start) => {
                        with_end_date(&p.stamp, Some(day))
                    }
                    _ => with_date(&p.stamp, day),
                };
                page.set_stamp(stamp.clone(), cx);
                // The last day picked: back to the start.
                if let Some(p) = page.picker.as_mut() {
                    p.end = false;
                }
                if matches!(event, CalendarEvent::Confirmed(_)) {
                    page.apply_date(Some(stamp), window, cx);
                }
            }),
            cx.subscribe_in(&clock, window, |page, _, event, window, cx| {
                let Some(p) = page.picker.as_ref() else {
                    return;
                };
                let (ClockEvent::Changed(t) | ClockEvent::Done(t)) = event;
                let stamp = if p.end {
                    with_end_time(&p.stamp, Some(*t))
                } else {
                    with_time(&p.stamp, Some(*t))
                };
                page.set_stamp(stamp.clone(), cx);
                if matches!(event, ClockEvent::Done(_)) {
                    page.apply_date(Some(stamp), window, cx);
                }
            }),
        ];
        // The calendar takes the keyboard after the event that opened us:
        // a click would otherwise hand focus back to the page.
        let focus = calendar.read(cx).focus_handle.clone();
        window.defer(cx, move |window, cx| window.focus(&focus, cx));
        self.picker = Some(Picker {
            target,
            origin: target,
            end: false,
            kind_open: false,
            fresh: false,
            stamp: base,
            step: Step::Date,
            focus: cx.focus_handle(),
            calendar,
            clock,
            _subs: subs,
        });
        cx.notify();
    }

    /// Edit the stamp and show it in the calendar and the clock.
    pub(crate) fn set_stamp(&mut self, stamp: Timestamp, cx: &mut Context<Self>) {
        let Some(p) = self.picker.as_mut() else {
            return;
        };
        p.stamp = stamp;
        p.sync(cx);
        cx.notify();
    }

    /// Edit the start or the end: of the dates on the date tab, of the
    /// times on the time tab. Nothing is set until a value is picked.
    pub(crate) fn edit_end(&mut self, end: bool, cx: &mut Context<Self>) {
        let Some(p) = self.picker.as_mut() else {
            return;
        };
        // An end time needs a start time first.
        if end && p.step == Step::Time && time_of(&p.stamp).is_none() {
            return;
        }
        p.end = end;
        p.sync(cx);
        cx.notify();
    }

    /// Drop the end of the range on the current tab.
    pub(crate) fn clear_end(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.picker.as_mut() else {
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

    /// A deadline becomes scheduled, or the other way round.
    pub(crate) fn set_kind(&mut self, to: PlanningKind, cx: &mut Context<Self>) {
        if let Some(Picker {
            target: PickTarget::Planning { kind, .. },
            stamp,
            ..
        }) = self.picker.as_mut()
        {
            *kind = to;
            // CLOSED records when it was done: an inactive date.
            stamp.active = to != PlanningKind::Closed;
            cx.notify();
        }
    }

    /// Tab and Shift+Tab: the next or previous tab of the picker.
    pub(crate) fn cycle_step(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(p) = self.picker.as_ref() else {
            return;
        };
        const ORDER: [Step; 3] = [Step::Date, Step::Time, Step::Repeat];
        let i = ORDER.iter().position(|s| *s == p.step).unwrap_or(0);
        let next = if forward { (i + 1) % 3 } else { (i + 2) % 3 };
        self.show_step(ORDER[next], window, cx);
    }

    /// Show a tab of the picker and give it the keyboard.
    pub(crate) fn show_step(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.picker.as_mut() else {
            return;
        };
        p.step = step;
        p.end = false;
        p.sync(cx);
        if step == Step::Time {
            p.clock
                .update(cx, |c, cx| c.set_mode(folio_kit::clock::Mode::Hour, cx));
        }
        self.focus_step(window, cx);
        cx.notify();
    }

    /// Give the keyboard to the tab's control, after a click elsewhere in
    /// the card took it.
    pub(crate) fn focus_step(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.picker.as_ref() else {
            return;
        };
        let focus = match p.step {
            Step::Date => p.calendar.read(cx).focus_handle.clone(),
            Step::Time => p.clock.read(cx).focus_handle.clone(),
            Step::Repeat => p.focus.clone(),
        };
        window.focus(&focus, cx);
    }

    /// Write the picked stamp (or remove it) and close the picker.
    pub(crate) fn apply_date(
        &mut self,
        stamp: Option<Timestamp>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(p) = self.picker.take() else { return };
        let before = self.editor.version;
        if let (PickTarget::Planning { heading, kind }, PickTarget::Planning { kind: now, .. }) =
            (p.origin, p.target)
            && kind != now
        {
            self.editor.set_planning(heading, kind, None);
        }
        match (p.target, stamp) {
            (PickTarget::Planning { heading, kind }, stamp) => {
                self.editor.set_planning(heading, kind, stamp)
            }
            (PickTarget::Atom { block, at }, Some(stamp)) => {
                self.editor.set_timestamp(block, at, stamp)
            }
            (PickTarget::Atom { block, at }, None) => self.editor.remove_atom(block, at),
        }
        window.focus(&self.focus, cx);
        self.changed(before, false, cx);
    }
}

/// Today, without a time: active for agenda dates, inactive for logs.
fn new_stamp(active: bool) -> Timestamp {
    Timestamp {
        active,
        when: When::At(Moment {
            date: today(),
            time: None,
            until: None,
        }),
        repeater: None,
        warning: None,
    }
}
