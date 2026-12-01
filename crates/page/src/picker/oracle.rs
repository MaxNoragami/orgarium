//! What each picker action should do, written apart from the picker's own
//! code: dates are read and changed here straight from `org_model`, so a
//! wrong rule in the picker is not checked against itself.
use super::{Action, Kind, Outcome, PickState, Tab};
use chrono::{NaiveDate, NaiveTime};
use org_model::{Moment, PlanningKind, Timestamp, When};
use ui_kit::calendar::{CalendarEvent as Cal, CalendarView, Nav};
use ui_kit::clock::ClockPick;

/// One end of a date: a day and a time.
pub(super) type End = (Option<NaiveDate>, Option<NaiveTime>);

pub(super) fn start(t: &Timestamp) -> End {
    match &t.when {
        When::At(m) | When::Range(m, _) => (Some(m.date), m.time),
        When::Diary(_) => (None, None),
    }
}

pub(super) fn end(t: &Timestamp) -> End {
    match &t.when {
        When::At(m) => (None, m.until),
        When::Range(_, b) => (Some(b.date), b.time),
        When::Diary(_) => (None, None),
    }
}

/// Does `t` end before it starts?
pub(super) fn reversed(t: &Timestamp) -> bool {
    match &t.when {
        When::At(m) => matches!((m.time, m.until), (Some(a), Some(b)) if b < a),
        When::Range(a, b) => {
            b.date < a.date
                || b.date == a.date && matches!((a.time, b.time), (Some(x), Some(y)) if y < x)
        }
        When::Diary(_) => false,
    }
}

/// Is `t` in order, or the date as opened?
fn fine(t: &Timestamp, base: &Timestamp) -> bool {
    !reversed(t) || t == base
}

fn when(t: &Timestamp, w: When) -> Timestamp {
    Timestamp {
        when: w,
        ..t.clone()
    }
}

/// The date with its start, or its end, on day `d`, if the picker takes it.
pub(super) fn day_pick(
    t: &Timestamp,
    base: &Timestamp,
    edit_end: bool,
    d: NaiveDate,
) -> Option<Timestamp> {
    let w = match (&t.when, edit_end) {
        (When::At(m), false) => When::At(Moment { date: d, ..*m }),
        (When::Range(a, b), false) => When::Range(Moment { date: d, ..*a }, *b),
        (When::Diary(_), false) => When::At(Moment {
            date: d,
            time: None,
            until: None,
        }),
        // An added end date is a later day; the same-day end time moves to it.
        (When::At(m), true) if d > m.date => When::Range(
            Moment { until: None, ..*m },
            Moment {
                date: d,
                time: m.until,
                until: None,
            },
        ),
        (When::Range(a, b), true) => When::Range(*a, Moment { date: d, ..*b }),
        _ => return None,
    };
    Some(when(t, w)).filter(|n| fine(n, base))
}

/// The date with its start's, or its end's, time at `h`, if the picker
/// takes it; none where that end has no time to set.
pub(super) fn time_pick(
    t: &Timestamp,
    base: &Timestamp,
    edit_end: bool,
    h: NaiveTime,
) -> Option<Timestamp> {
    let w = match (&t.when, edit_end) {
        (When::At(m), false) => When::At(Moment {
            time: Some(h),
            ..*m
        }),
        (When::Range(a, b), false) => When::Range(
            Moment {
                time: Some(h),
                ..*a
            },
            *b,
        ),
        (When::At(m), true) if m.time.is_some() => When::At(Moment {
            until: Some(h),
            ..*m
        }),
        (When::Range(a, b), true) => When::Range(
            *a,
            Moment {
                time: Some(h),
                ..*b
            },
        ),
        _ => return None,
    };
    Some(when(t, w)).filter(|n| fine(n, base))
}

/// A time the edited end cannot take moves to the nearest one it can:
/// the end's own time as opened if `h` is in its hour, else the other end's
/// time on the same day. None if neither keeps the date in order.
fn nearest(t: &Timestamp, base: &Timestamp, edit_end: bool, h: NaiveTime) -> Option<Timestamp> {
    use chrono::Timelike;
    let own = if edit_end { end(base).1 } else { start(base).1 };
    if let Some(o) = own.filter(|o| o.hour() == h.hour())
        && let Some(w) = time_pick(t, base, edit_end, o)
    {
        return Some(w);
    }
    let same_day = match &t.when {
        When::At(_) => true,
        When::Range(a, b) => a.date == b.date,
        When::Diary(_) => false,
    };
    let bound = match (same_day, edit_end) {
        (true, true) => start(t).1.map(|lo| h.max(lo)),
        (true, false) => end(t).1.map(|hi| h.min(hi)),
        _ => None,
    };
    time_pick(t, base, edit_end, bound.unwrap_or(h))
}

/// Shift with an arrow: the end goes to `to`, or the date is one day again
/// back on its start, keeping a same-day end time that is in order.
fn extend(t: &Timestamp, to: NaiveDate) -> Timestamp {
    let w = match &t.when {
        When::At(m) if to > m.date => When::Range(
            Moment { until: None, ..*m },
            Moment {
                date: to,
                time: m.until,
                until: None,
            },
        ),
        When::Range(a, b) if to > a.date => When::Range(*a, Moment { date: to, ..*b }),
        When::Range(a, b) if to == a.date => When::At(Moment {
            until: b.time.filter(|e| a.time.is_some_and(|s| *e >= s)),
            ..*a
        }),
        w => w.clone(),
    };
    when(t, w)
}

/// Does the card show the start and end row on its tab?
pub(super) fn ends_row(s: &PickState) -> bool {
    match s.tab {
        Tab::Date => s.kind == Kind::Text && start(&s.stamp).0.is_some(),
        Tab::Time => start(&s.stamp).1.is_some(),
        Tab::Repeat => false,
    }
}

/// Done: an unchanged date as opened writes nothing; a new one is written.
fn done(s: &PickState, stamp: &Timestamp) -> Outcome {
    match !s.new && *stamp == s.base && s.kind == s.origin {
        true => Outcome::Close,
        false => Outcome::Write(Some(stamp.clone())),
    }
}

/// The days a gesture ending in `a` ran between, if it was a drag.
fn dragged(was: &PickState, a: &Action) -> Option<(NaiveDate, NaiveDate)> {
    match (a, was.drag) {
        (Action::Calendar(Cal::Release(at)), Some((x, y))) => Some((x, at.unwrap_or(y))),
        _ => None,
    }
}

/// Check what `a` did, from `was` to `now` with outcome `out`.
pub(super) fn expect(was: &PickState, a: &Action, now: &PickState, out: &Outcome) {
    let (t, n) = (&was.stamp, &now.stamp);
    let unchanged = |why: &str| assert_eq!((t, out), (n, &Outcome::Open), "{why}");
    match *a {
        Action::Calendar(e) if was.tab == Tab::Date => calendar(was, e, now, out),
        Action::Clock(e) if was.tab == Tab::Time => {
            match was.clock.clone().apply(&e) {
                Some(ClockPick::Changed(h) | ClockPick::Done(h)) => {
                    let want = time_pick(t, &was.base, was.end, h)
                        .or_else(|| nearest(t, &was.base, was.end, h));
                    assert_eq!(n, want.as_ref().unwrap_or(t), "the time for {h}");
                }
                None => assert_eq!(t, n, "the clock proposed nothing"),
            }
            match was.clock.clone().apply(&e) {
                Some(ClockPick::Done(_)) => assert_eq!(out, &done(was, n), "Enter on the minutes"),
                _ => assert_eq!(out, &Outcome::Open),
            }
        }
        Action::Done => assert_eq!(out, &done(was, t), "Done"),
        Action::Escape | Action::Outside => assert_eq!(out, &Outcome::Close),
        Action::Remove => match was.new {
            true => assert_eq!(out, &Outcome::Close, "nothing to remove"),
            false => assert_eq!(out, &Outcome::Write(None)),
        },
        Action::AllDay if was.tab == Tab::Time => {
            assert_eq!(out, &Outcome::Open, "All day waits for Done");
            let day = ((start(t).0, None), (end(t).0, None));
            let mut stays = t.clone();
            match &mut stays.when {
                When::At(m) => (m.time, m.until) = (None, None),
                When::Range(a, b) => (a.time, b.time) = (None, None),
                When::Diary(_) => {}
            }
            match fine(&stays, &was.base) {
                true => assert_eq!((start(n), end(n)), day),
                false => assert_eq!(t, n, "All day that would leave the date reversed"),
            }
        }
        Action::Planning(k) if matches!(was.kind, Kind::Planning(_)) && !was.taken.contains(&k) => {
            assert_eq!(now.kind, Kind::Planning(k));
            let diary = start(t).0.is_none();
            assert_eq!(n.active, k != PlanningKind::Closed || diary);
        }
        Action::Active(b) if was.kind == Kind::Text => {
            assert_eq!(n.active, b || start(t).0.is_none());
        }
        Action::Repeat(every) if was.tab == Tab::Repeat && start(t).0.is_some() => {
            assert_eq!(n.repeater.map(|r| (r.value, r.unit)), every);
        }
        Action::Remind(before) if was.tab == Tab::Repeat && start(t).0.is_some() => {
            assert_eq!(n.warning.map(|w| (w.value, w.unit)), before);
        }
        Action::EditEnd(e) if ends_row(was) => assert_eq!(now.end, e),
        Action::RemoveEnd if ends_row(was) => assert_eq!(start(t), start(n), "the start stays"),
        Action::Tab(_) | Action::NextTab(_) | Action::RepeatKind(_) => {}
        // A control the card does not show.
        _ => {
            unchanged("a hidden or disabled control");
            assert_eq!((was.end, was.tab, was.kind), (now.end, now.tab, now.kind));
        }
    }
}

/// The start and end days of `t`'s range, if it has one the picker can drag.
fn range_days(s: &PickState, t: &Timestamp) -> Option<(NaiveDate, NaiveDate)> {
    match &t.when {
        When::Range(a, b) if s.kind == Kind::Text => Some((a.date, b.date)),
        _ => None,
    }
}

/// The end a press on `x` holds: an end day of the range, the end if both.
fn held(s: &PickState, t: &Timestamp, x: NaiveDate) -> Option<bool> {
    let (a, b) = range_days(s, t)?;
    match () {
        _ if x == b => Some(true),
        _ if x == a => Some(false),
        _ => None,
    }
}

/// A click on `d`: the date it leaves and the end it moved. With a range,
/// the nearer end moves, the end when both are as near, or the other end
/// if the nearer one cannot take `d`; else the edited end.
pub(super) fn click(s: &PickState, t: &Timestamp, d: NaiveDate) -> Option<(Timestamp, bool)> {
    let ends = match range_days(s, t) {
        Some((a, b)) => {
            let near = (d - b).num_days().abs() <= (d - a).num_days().abs();
            vec![near, !near]
        }
        None => vec![s.end],
    };
    ends.into_iter()
        .find_map(|e| day_pick(t, &s.base, e, d).map(|n| (n, e)))
}

/// The held end let go on `d`: the date it leaves and whether `d` is now
/// the end. Past the other end the two swap, each keeping its time.
pub(super) fn drop(
    s: &PickState,
    t: &Timestamp,
    end: bool,
    d: NaiveDate,
) -> Option<(Timestamp, bool)> {
    let When::Range(a, b) = &t.when else {
        return None;
    };
    let past = if end { d < a.date } else { d > b.date };
    if !past {
        return day_pick(t, &s.base, end, d).map(|n| (n, end));
    }
    let other = if end { a.date } else { b.date };
    let w = When::Range(
        Moment {
            date: d.min(other),
            ..*a
        },
        Moment {
            date: d.max(other),
            ..*b
        },
    );
    Some((when(t, w), !end))
}

/// Check a pick that left `want`, or nothing, and the end it moved to `d`.
fn picked(
    was: &PickState,
    now: &PickState,
    out: &Outcome,
    want: Option<(Timestamp, bool)>,
    d: NaiveDate,
) {
    match want {
        Some((want, e)) => {
            assert_eq!(&now.stamp, &want, "the pick on {d}");
            assert_eq!(now.end, e, "the keys go on with the end moved");
            assert_eq!(now.calendar.cursor(), d, "the cursor");
        }
        None => assert_eq!(
            (&was.stamp, out),
            (&now.stamp, &Outcome::Open),
            "a day no end can take"
        ),
    }
}

/// Check what calendar event `e` did on the date tab.
fn calendar(was: &PickState, e: Cal, now: &PickState, out: &Outcome) {
    let (t, n) = (&was.stamp, &now.stamp);
    let unchanged = |why: &str| assert_eq!((t, out), (n, &Outcome::Open), "{why}");
    let range = was.kind == Kind::Text && start(t).0.is_some();
    match e {
        Cal::Activate(d) => picked(was, now, out, click(was, t, d), d),
        Cal::Release(_) => match dragged(was, &Action::Calendar(e)) {
            Some((x, y)) if x != y && held(was, t, x).is_some() => {
                let end = held(was, t, x).unwrap_or_default();
                picked(was, now, out, drop(was, t, end, y), y)
            }
            Some((x, y)) if x != y && range => {
                let (x, y) = (x.min(y), x.max(y));
                assert_eq!(
                    (start(n), end(n)),
                    ((Some(x), start(t).1), (Some(y), end(t).1)),
                    "a drag"
                );
                assert!(!now.end, "the start next");
            }
            Some((_, y)) => picked(was, now, out, click(was, t, y), y),
            None => unchanged("a release with no press"),
        },
        Cal::Press(_) | Cal::Drag(_) => {
            assert_eq!(t, n, "nothing is picked before the release");
            if let Some((x, y)) = now.drag
                && x != y
                && let Some(end) = held(now, n, x)
            {
                let want = match drop(now, n, end, y) {
                    Some((d, _)) => (start(&d).0, end_of(&d)),
                    None => (start(n).0, end_of(n)),
                };
                assert_eq!(
                    now.band(),
                    want.0.zip(want.1),
                    "the band follows the held end"
                );
            }
        }
        Cal::Key(Nav::Pick, _) if was.calendar.view() == CalendarView::Day => {
            match day_pick(t, &was.base, was.end, was.calendar.cursor()) {
                Some(want) => {
                    assert_eq!(n, &want, "Enter on the cursor's day");
                    assert_eq!(out, &done(was, &want), "Enter writes");
                }
                None => unchanged("Enter on a day the edited end cannot take"),
            }
        }
        Cal::Key(nav, true) if nav != Nav::Pick => {
            let to = (was.calendar.view() == CalendarView::Day && range)
                .then(|| was.calendar.step(end(t).0.or(start(t).0)?, nav))
                .flatten();
            match to {
                Some(to) => {
                    assert_eq!(n, &extend(t, to), "Shift moves the end");
                    assert_eq!(
                        now.end,
                        end(n).0.is_some(),
                        "the keys edit the end while there is one"
                    );
                }
                None => assert_eq!(t, n, "Shift outside the days"),
            }
        }
        _ => assert_eq!(t, n, "moving about the calendar"),
    }
}

/// The end day of a range.
fn end_of(t: &Timestamp) -> Option<NaiveDate> {
    match &t.when {
        When::Range(_, b) => Some(b.date),
        _ => None,
    }
}

/// The days drawn disabled are those the next pick cannot take: a drop
/// while an end is held, else a click, or Enter with the keyboard.
pub(super) fn disabled(s: &PickState) {
    if s.tab != Tab::Date || s.calendar.view() != CalendarView::Day {
        return;
    }
    let t = &s.stamp;
    let hold = s.drag.and_then(|(x, _)| held(s, t, x));
    for d in s.calendar.weeks().into_iter().flatten() {
        let (mouse, keys) = match hold {
            Some(end) => {
                let ok = drop(s, t, end, d).is_some();
                (ok, ok)
            }
            None => (
                click(s, t, d).is_some(),
                day_pick(t, &s.base, s.end, d).is_some(),
            ),
        };
        assert_eq!(
            (s.takes(d, false), s.takes(d, true)),
            (mouse, keys),
            "{d} drawn"
        );
    }
}

/// The rules that hold after every step.
pub(super) fn always(was: &PickState, a: &Action, now: &PickState) {
    let (t, n) = (&was.stamp, &now.stamp);
    if reversed(n) {
        assert_eq!(
            (start(n), end(n)),
            (start(&now.base), end(&now.base)),
            "a new end before its start"
        );
    }
    let drag = dragged(was, a).is_some_and(|(x, y)| x != y);
    if !drag && *a != Action::AllDay {
        assert!(start(t) == start(n) || end(t) == end(n), "both ends moved");
    }
    let org = org_syntax::write_timestamp(n);
    assert_eq!(
        org_syntax::parse_timestamp(&org).map(|p| p.0).as_ref(),
        Some(n),
        "{org}"
    );
}
