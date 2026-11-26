//! The date picker: a typed field, then a calendar and a clock face, in
//! the order a phone asks (date, then time), and repeat and reminder
//! options. Every control edits one stamp; Done or Enter writes it.
use crate::view::PageView;
use chrono::{NaiveDate, NaiveTime};
use folio_doc::{Moment, PlanningKind, Timestamp, When};
use folio_edit::{Pos, read_date::read_date};
use folio_kit::calendar::{CalendarEvent, CalendarState, Date};
use folio_kit::clock::{ClockEvent, ClockState};
use gpui::{AppContext, Context, Entity, Subscription, Window};
use gpui_base::input::{InputEvent, InputState};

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
    /// The stamp as edited so far.
    pub stamp: Timestamp,
    /// Does the typed text read as a date?
    pub typed_ok: bool,
    pub step: Step,
    pub(crate) input: Entity<InputState>,
    pub(crate) calendar: Entity<CalendarState>,
    pub(crate) clock: Entity<ClockState>,
    _subs: Vec<Subscription>,
}

pub fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

pub fn date_of(t: &Timestamp) -> Option<NaiveDate> {
    match &t.when {
        When::At(m) | When::Range(m, _) => Some(m.date),
        When::Diary(_) => None,
    }
}

pub fn time_of(t: &Timestamp) -> Option<NaiveTime> {
    match &t.when {
        When::At(m) | When::Range(m, _) => m.time,
        When::Diary(_) => None,
    }
}

/// `t` moved to `day`; a range keeps its length.
pub fn with_date(t: &Timestamp, day: NaiveDate) -> Timestamp {
    let mut t = t.clone();
    t.when = match t.when {
        When::At(m) => When::At(Moment { date: day, ..m }),
        When::Range(a, b) => {
            let shift = day - a.date;
            When::Range(
                Moment { date: day, ..a },
                Moment {
                    date: b.date + shift,
                    ..b
                },
            )
        }
        When::Diary(_) => When::At(Moment {
            date: day,
            time: None,
            until: None,
        }),
    };
    t
}

/// `t` at `time`, or all day; an end time goes with the time.
pub fn with_time(t: &Timestamp, time: Option<NaiveTime>) -> Timestamp {
    let mut t = t.clone();
    if let When::At(m) | When::Range(m, _) = &mut t.when {
        if time.is_none() {
            m.until = None;
        } else if let (Some(old), Some(until), Some(new)) = (m.time, m.until, time) {
            // Keep the length of a time range.
            m.until = Some(until + (new - old));
        }
        m.time = time;
    }
    t
}

/// The typed form of a stamp, as the picker's field shows it.
pub fn typed(t: &Timestamp) -> String {
    let org = folio_org::write_timestamp(t);
    let inner = org.trim_matches(['<', '>', '[', ']']);
    // Drop the day name: it follows from the date.
    let mut parts = inner.split(' ').collect::<Vec<_>>();
    if parts.len() > 1 && parts[1].chars().all(char::is_alphabetic) {
        parts.remove(1);
    }
    parts.join(" ")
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

    /// Alt+S / Alt+D: schedule the caret's heading or give it a deadline.
    pub(crate) fn pick_planning(
        &mut self,
        kind: PlanningKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(heading) = self.editor.heading_of(self.editor.sel.head.block) else {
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
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(typed(&base))
                .placeholder("tomorrow 10:00, fri, +2w …")
        });
        let day = date_of(&base).unwrap_or_else(today);
        let calendar = cx.new(|cx| {
            let mut c = CalendarState::new(cx);
            c.set_date(Date::Single(Some(day)));
            c
        });
        let at = time_of(&base).unwrap_or_else(|| NaiveTime::from_hms_opt(9, 0, 0).unwrap());
        let clock = cx.new(|cx| ClockState::new(at, cx));
        let subs = vec![
            cx.subscribe_in(&input, window, |page, input, event, window, cx| {
                let text = input.read(cx).value().to_string();
                let Some(p) = page.picker.as_mut() else {
                    return;
                };
                let read = read_date(&text, &p.stamp, today());
                p.typed_ok = read.is_some();
                match event {
                    InputEvent::Change => {
                        if let Some(stamp) = read {
                            page.set_stamp(stamp, false, window, cx);
                        }
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => {
                        if let Some(stamp) = read {
                            page.apply_date(Some(stamp), window, cx);
                        }
                    }
                    _ => {}
                }
            }),
            cx.subscribe_in(&calendar, window, |page, _, event, window, cx| {
                let CalendarEvent::Selected(date) = event;
                let (Some(p), Some(day)) = (page.picker.as_ref(), date.start()) else {
                    return;
                };
                // Stay on the calendar: the time is a tab away, and a
                // date alone is often all a note needs.
                let stamp = with_date(&p.stamp, day);
                page.set_stamp(stamp, true, window, cx);
            }),
            cx.subscribe_in(&clock, window, |page, _, event, window, cx| {
                let Some(p) = page.picker.as_ref() else {
                    return;
                };
                let (ClockEvent::Changed(t) | ClockEvent::Done(t)) = event;
                let stamp = with_time(&p.stamp, Some(*t));
                page.set_stamp(stamp.clone(), true, window, cx);
                if matches!(event, ClockEvent::Done(_)) {
                    page.apply_date(Some(stamp), window, cx);
                }
            }),
        ];
        // After the event that opened us: a click would otherwise hand
        // focus back to the page.
        let field = input.clone();
        window.defer(cx, move |window, cx| {
            field.update(cx, |i, cx| i.focus(window, cx))
        });
        self.picker = Some(Picker {
            target,
            stamp: base,
            typed_ok: true,
            step: Step::Date,
            input,
            calendar,
            clock,
            _subs: subs,
        });
        cx.notify();
    }

    /// Edit the stamp; show it in the calendar, the clock and, unless the
    /// edit came from there, the typed field.
    pub(crate) fn set_stamp(
        &mut self,
        stamp: Timestamp,
        to_field: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(p) = self.picker.as_mut() else {
            return;
        };
        if let Some(day) = date_of(&stamp) {
            p.calendar.update(cx, |c, cx| {
                if c.date().start() != Some(day) {
                    c.set_date(Date::Single(Some(day)));
                    cx.notify();
                }
            });
        }
        if let Some(t) = time_of(&stamp) {
            p.clock.update(cx, |c, cx| {
                if c.time() != t {
                    c.set_time(t, cx)
                }
            });
        }
        if to_field {
            let text = typed(&stamp);
            p.input.update(cx, |i, cx| i.set_value(text, window, cx));
            p.typed_ok = true;
        }
        p.stamp = stamp;
        cx.notify();
    }

    /// Show the calendar or the clock, and give it the keyboard.
    pub(crate) fn show_step(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.picker.as_mut() else {
            return;
        };
        p.step = step;
        let focus = match step {
            Step::Date => p.calendar.read(cx).focus_handle.clone(),
            Step::Time => {
                p.clock
                    .update(cx, |c, cx| c.set_mode(folio_kit::clock::Mode::Hour, cx));
                p.clock.read(cx).focus_handle.clone()
            }
            Step::Repeat => {
                cx.notify();
                return;
            }
        };
        window.defer(cx, move |window, cx| window.focus(&focus, cx));
        cx.notify();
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
