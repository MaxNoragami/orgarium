//! What the calendar's events should do, for `oracle.rs`: clicks, drags,
//! a held end of a range, and the keys. The reference follows a press from
//! the events alone, as [`Press`], and never reads the picker's own.
use super::oracle::{day_pick, done, end, ends_row, extend, start, when};
use super::{Action, Kind, Outcome, PickState, Tab};
use chrono::NaiveDate;
use org_model::{Moment, Timestamp, When};
use ui_kit::calendar::{CalendarEvent as Cal, CalendarView, Nav};

/// A press on a day as the events tell it: the day pressed, the day of the
/// last drag, the end of the range held when the button went down, and
/// whether a drag came or the month turned under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Press {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub held: Option<bool>,
    pub moved: bool,
}

/// Does the card show the control that sends `a` in state `s`?
fn shown(s: &PickState, a: &Action) -> bool {
    match a {
        Action::Calendar(_) => s.tab == Tab::Date,
        Action::Clock(_) | Action::AllDay => s.tab == Tab::Time,
        Action::Repeat(_) | Action::RepeatKind(_) | Action::Remind(_) => s.tab == Tab::Repeat,
        Action::EditEnd(_) | Action::RemoveEnd => ends_row(s),
        Action::Planning(k) => matches!(s.kind, Kind::Planning(_)) && !s.taken.contains(k),
        Action::Active(_) => s.kind == Kind::Text,
        _ => true,
    }
}

/// The press after `a`, from the press before it, in state `was`. A press
/// lasts through drags, Page Up and Page Down, and other keys, which it
/// ignores. A release, Escape, a cancel, a move with the button up, or any
/// other action the card shows ends it.
pub(super) fn follow(press: Option<Press>, was: &PickState, a: &Action) -> Option<Press> {
    if !shown(was, a) {
        return press;
    }
    match *a {
        Action::Calendar(Cal::Press(d)) => Some(Press {
            from: d,
            to: d,
            held: held(was, &was.stamp, d),
            moved: false,
        }),
        Action::Calendar(Cal::Drag(d)) => press.map(|p| Press {
            to: d,
            moved: true,
            ..p
        }),
        Action::Calendar(Cal::Key(Nav::PageUp | Nav::PageDown, false)) => {
            press.map(|p| Press { moved: true, ..p })
        }
        Action::Calendar(Cal::Key(..)) => press,
        _ => None,
    }
}

/// While a press is held, a key other than Page Up or Page Down changes
/// nothing, and Escape or a cancel lets go of the press and leaves the
/// card open. True if `a` was one of those.
pub(super) fn held_back(was: &PickState, a: &Action, now: &PickState, out: &Outcome) -> bool {
    let stays = |why: &str| {
        assert_eq!((&was.stamp, out), (&now.stamp, &Outcome::Open), "{why}");
        assert_eq!(was.end, now.end, "{why}: the edited end");
    };
    match *a {
        Action::Calendar(Cal::Key(Nav::PageUp | Nav::PageDown, false)) => false,
        Action::Calendar(Cal::Key(..)) if was.tab == Tab::Date => {
            stays("a key while an end is held");
            true
        }
        Action::Escape | Action::Calendar(Cal::Cancel) => {
            stays("Escape or a cancel while a press is held");
            true
        }
        _ => false,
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
/// A time range on one day has its day as both ends.
fn held(s: &PickState, t: &Timestamp, x: NaiveDate) -> Option<bool> {
    let (a, b) = match &t.when {
        When::At(m) if s.kind == Kind::Text && m.until.is_some() => (m.date, m.date),
        _ => range_days(s, t)?,
    };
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
    let (a, b) = match &t.when {
        When::Range(a, b) => (*a, *b),
        When::At(m) if m.until.is_some() => (
            Moment { until: None, ..*m },
            Moment {
                time: m.until,
                until: None,
                ..*m
            },
        ),
        _ => return None,
    };
    let past = if end { d < a.date } else { d > b.date };
    if !past {
        return day_pick(t, &s.base, end, d).map(|n| (n, end));
    }
    let other = if end { a.date } else { b.date };
    let w = When::Range(
        Moment {
            date: d.min(other),
            ..a
        },
        Moment {
            date: d.max(other),
            ..b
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

/// The days of a range, first and last.
fn days(t: &Timestamp) -> Option<(NaiveDate, NaiveDate)> {
    match &t.when {
        When::Range(a, b) => Some((a.date, b.date)),
        _ => None,
    }
}

/// The band while the press `p` is held on a range `t`, if it moved.
fn band(s: &PickState, t: &Timestamp, p: Press) -> Option<Option<(NaiveDate, NaiveDate)>> {
    if !p.moved || p.to == p.from {
        return None;
    }
    Some(match p.held {
        Some(end) => drop(s, t, end, p.to).map_or(days(t), |(d, _)| days(&d)),
        None => Some((p.from.min(p.to), p.from.max(p.to))),
    })
}

/// Check the release of the press `p` on `at`.
fn release(was: &PickState, now: &PickState, out: &Outcome, p: Press, at: Option<NaiveDate>) {
    let (t, n) = (&was.stamp, &now.stamp);
    if !p.moved {
        return picked(was, now, out, click(was, t, p.from), p.from);
    }
    let Some(b) = at.filter(|b| *b != p.from) else {
        return assert_eq!(
            (t, out),
            (n, &Outcome::Open),
            "let go off the days or in place"
        );
    };
    let range = was.kind == Kind::Text && start(t).0.is_some();
    match p.held {
        Some(end) => picked(was, now, out, drop(was, t, end, b), b),
        None if range => {
            let (x, y) = (p.from.min(b), p.from.max(b));
            let want = ((Some(x), start(t).1), (Some(y), end(t).1));
            assert_eq!((start(n), end(n)), want, "a drag");
            assert!(!now.end, "the start next");
        }
        None => picked(was, now, out, click(was, t, b), b),
    }
}

/// Check what calendar event `e` did on the date tab.
pub(super) fn calendar(
    was: &PickState,
    e: Cal,
    now: &PickState,
    out: &Outcome,
    press: Option<Press>,
) {
    let (t, n) = (&was.stamp, &now.stamp);
    let unchanged = |why: &str| assert_eq!((t, out), (n, &Outcome::Open), "{why}");
    let range = was.kind == Kind::Text && start(t).0.is_some();
    match e {
        Cal::Activate(d) => picked(was, now, out, click(was, t, d), d),
        Cal::Release(at) => match press {
            Some(p) => release(was, now, out, p, at),
            None => unchanged("a release with no press"),
        },
        Cal::Press(_) | Cal::Drag(_) => {
            assert_eq!(t, n, "nothing is picked before the release");
            let p = follow(press, was, &Action::Calendar(e));
            if let Some(want) = p.and_then(|p| band(was, t, p)) {
                assert_eq!(now.band(), want, "the band follows the drag");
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

/// The press the picker holds is the one the reference follows, and the
/// days drawn disabled are those the next pick cannot take: a drop while
/// an end is held, where the day pressed stays as it is, else a click, or
/// Enter with the keyboard.
pub(super) fn holds(s: &PickState, press: Option<Press>) {
    assert_eq!(s.drag.is_some(), press.is_some(), "a press is held");
    let hold = press.and_then(|p| p.held);
    assert_eq!(s.grabbed(), hold, "the end held");
    let from = press.map(|p| p.from);
    if s.tab != Tab::Date || s.calendar.view() != CalendarView::Day {
        return;
    }
    let t = &s.stamp;
    for d in s.calendar.weeks().into_iter().flatten() {
        let (mouse, keys) = match hold {
            Some(end) => {
                let ok = Some(d) == from || drop(s, t, end, d).is_some();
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
