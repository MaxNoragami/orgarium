//! What each picker action should do, written apart from the picker's own
//! code: dates are read and changed here straight from `org_model`, so a
//! wrong rule in the picker is not checked against itself.
use super::oracle_days::{Press, calendar, held_back};
use super::{Action, Kind, Outcome, PickState, Tab};
use chrono::{NaiveDate, NaiveTime};
use org_model::{Moment, PlanningKind, Timestamp, When};
use ui_kit::calendar::CalendarEvent as Cal;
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
pub(super) fn fine(t: &Timestamp, base: &Timestamp) -> bool {
    !reversed(t) || t == base
}

pub(super) fn when(t: &Timestamp, w: When) -> Timestamp {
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
pub(super) fn extend(t: &Timestamp, to: NaiveDate) -> Timestamp {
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
pub(super) fn done(s: &PickState, stamp: &Timestamp) -> Outcome {
    match !s.new && *stamp == s.base && s.kind == s.origin {
        true => Outcome::Close,
        false => Outcome::Write(Some(stamp.clone())),
    }
}

/// Check what `a` did, from `was` to `now` with outcome `out`, with the
/// press the reference follows, as it was before `a`.
pub(super) fn expect(
    was: &PickState,
    a: &Action,
    now: &PickState,
    out: &Outcome,
    press: Option<Press>,
) {
    let (t, n) = (&was.stamp, &now.stamp);
    let unchanged = |why: &str| assert_eq!((t, out), (n, &Outcome::Open), "{why}");
    if press.is_some() && held_back(was, a, now, out) {
        return;
    }
    match *a {
        Action::Calendar(e) if was.tab == Tab::Date => calendar(was, e, now, out, press),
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

/// The rules that hold after every step.
pub(super) fn always(was: &PickState, a: &Action, now: &PickState, press: Option<Press>) {
    let (t, n) = (&was.stamp, &now.stamp);
    if reversed(n) {
        assert_eq!(
            (start(n), end(n)),
            (start(&now.base), end(&now.base)),
            "a new end before its start"
        );
    }
    let drag = match (a, press) {
        (Action::Calendar(Cal::Release(Some(at))), Some(p)) => p.moved && *at != p.from,
        _ => false,
    };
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
