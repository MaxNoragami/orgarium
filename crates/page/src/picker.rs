//! The date picker: tabs for the date (a calendar), the time (a clock
//! face) and repeat and reminder options. Every control edits one stamp;
//! Done or Enter writes it. Typed dates belong in the text itself.
use crate::stamp::*;
use crate::view::PageView;
use chrono::{NaiveDate, NaiveTime};
use gpui::{
    AppContext, Context, Entity, FocusHandle, Pixels, Point, Subscription, Window, point, px,
};
use org_edit::Pos;
use org_model::{PlanningKind, Timestamp};
use ui_kit::calendar::{CalendarEvent, CalendarState, Date};
use ui_kit::clock::{ClockEvent, ClockState};

/// What the picker edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickTarget {
    /// A stamp of a heading's planning line; set or added on apply.
    Planning { heading: usize, kind: PlanningKind },
    /// A timestamp in text, at a model offset.
    Atom { block: usize, at: usize },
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
    fn sync(&self, cx: &mut gpui::App) {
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
    fn bounds(&self, cx: &mut gpui::App) {
        let t = &self.stamp;
        let start = date_of(t);
        let span = start.zip(end_date(t));
        // Start and end move on their own; each may only go as far as the
        // other: the end after the start, the start before the end.
        let one_day = chrono::Days::new(1);
        let last = end_date(t).map(|e| match ends_early(&with_date(t, e)) {
            true => e.checked_sub_days(one_day).unwrap_or(e),
            false => e,
        });
        let (lo, hi) = if self.end {
            (start.and_then(|d| d.checked_add_days(one_day)), None)
        } else {
            (None, last)
        };
        let same_day = end_date(t).is_none_or(|e| Some(e) == start);
        let minute = chrono::TimeDelta::minutes(1);
        let (tlo, thi) = match (self.end, time_of(t), end_time(t)) {
            (true, Some(start), _) if same_day => (Some(start + minute), None),
            (false, _, Some(until)) if same_day => (None, Some(until - minute)),
            _ => (None, None),
        };
        self.clock.update(cx, |c, _| c.set_limits(tlo, thi));
        self.calendar.update(cx, |c, cx| {
            c.set_limits(lo, hi);
            c.set_span(span);
            c.set_anchor(start.filter(|_| self.end));
            cx.notify();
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
            Some(org_model::BlockKind::Heading(_))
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
        let org_model::AtomKind::Timestamp(t) = &atom.kind else {
            return;
        };
        let target = PickTarget::Atom {
            block: pos.block,
            at: pos.offset,
        };
        self.open_picker(target, t.clone(), window, cx);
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
        let subs = subscribe(&calendar, &clock, window, cx);
        let focus = calendar.read(cx).focus_handle.clone();
        window.defer(cx, move |window, cx| window.focus(&focus, cx));
        let picker = self.picker_mut().insert(Picker {
            target,
            origin: target,
            end: false,
            fresh: false,
            stamp: base,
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

fn subscribe<V: PickerHost>(
    calendar: &Entity<CalendarState>,
    clock: &Entity<ClockState>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Vec<Subscription> {
    vec![
        cx.subscribe_in(calendar, window, |page, _, event, window, cx| {
            let (CalendarEvent::Selected(date) | CalendarEvent::Confirmed(date)) = event;
            let (Some(p), Some(day)) = (page.picker().as_ref(), date.start()) else {
                return;
            };
            let stamp = match end_date(&p.stamp).or(date_of(&p.stamp)) {
                Some(start) if p.end && day > date_of(&p.stamp).unwrap_or(start) => {
                    with_end_date(&p.stamp, Some(day))
                }
                _ => with_date(&p.stamp, day),
            };
            page.set_stamp(stamp.clone(), cx);
            if let Some(p) = page.picker_mut().as_mut() {
                p.end = false;
                p.bounds(cx);
            }
            if matches!(event, CalendarEvent::Confirmed(_)) {
                page.apply_date(Some(stamp), window, cx);
            }
        }),
        cx.subscribe_in(clock, window, |page, _, event, window, cx| {
            let Some(p) = page.picker().as_ref() else {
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
    ]
}

impl PickerHost for PageView {
    fn picker(&self) -> &Option<Picker> {
        &self.picker
    }
    fn picker_mut(&mut self) -> &mut Option<Picker> {
        &mut self.picker
    }
    fn picker_anchor(&self) -> Option<Point<Pixels>> {
        let p = self.picker.as_ref()?;
        let PickTarget::Planning { heading, kind } = p.origin else {
            let PickTarget::Atom { block, at } = p.target else {
                return None;
            };
            let (caret, h) = self.layout.caret(Pos::new(block, at))?;
            return Some(self.to_window(caret + point(px(-6.), h + px(4.))));
        };
        let item = self
            .editor
            .planning(heading)
            .and_then(|pl| pl.items.iter().position(|it| it.kind == kind));
        let chip = item.and_then(|n| {
            [heading, heading + 1].into_iter().find_map(|i| {
                let b = self.layout.block(i)?;
                let c = b
                    .chips
                    .iter()
                    .find(|c| c.kind == crate::chips::ChipKind::Planning(n))?;
                Some(point(c.bounds.left(), c.bounds.bottom() + b.top + px(4.)))
            })
        });
        if let Some(at) = chip {
            return Some(self.to_window(at));
        }
        let end = Pos::new(heading, self.editor.len(heading));
        let (caret, h) = self.layout.caret(end)?;
        Some(self.to_window(caret + point(px(-6.), h + px(4.))))
    }
    fn dismiss_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_picker(cx);
        window.focus(&self.focus, cx);
        cx.notify();
    }
    /// Write the picked stamp (or remove it) and close the picker.
    fn apply_date(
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
            (PickTarget::Source { .. }, _) => return,
        }
        window.focus(&self.focus, cx);
        self.changed(before, false, cx);
    }
}
