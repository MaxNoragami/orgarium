//! Reading and changing the parts of a timestamp the picker edits: the
//! date, the time, and the end of a range.
use chrono::{NaiveDate, NaiveTime};
use org_model::{Moment, Timestamp, When};

/// Today, without a time: active for agenda dates, inactive for logs.
pub fn new_stamp(active: bool) -> Timestamp {
    Timestamp {
        active,
        when: When::At(Moment {
            date: crate::picker::today(),
            time: None,
            until: None,
        }),
        repeater: None,
        warning: None,
    }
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

/// `t` starting on `day`; the end of a range stays where it is.
pub fn with_date(t: &Timestamp, day: NaiveDate) -> Timestamp {
    let mut t = t.clone();
    t.when = match t.when {
        When::At(m) => When::At(Moment { date: day, ..m }),
        When::Range(a, b) => When::Range(Moment { date: day, ..a }, b),
        When::Diary(_) => When::At(Moment {
            date: day,
            time: None,
            until: None,
        }),
    };
    t
}

/// `t` starting at `time`, or all day (and then no end time either); an
/// end time stays where it is.
pub fn with_time(t: &Timestamp, time: Option<NaiveTime>) -> Timestamp {
    let mut t = t.clone();
    if let When::At(m) | When::Range(m, _) = &mut t.when {
        if time.is_none() {
            m.until = None;
        }
        m.time = time;
    }
    t
}

/// The last day of a date range.
pub fn end_date(t: &Timestamp) -> Option<NaiveDate> {
    match &t.when {
        When::Range(_, b) => Some(b.date),
        _ => None,
    }
}

/// When it ends: a same-day `10:00-11:30`, or a range's last time.
pub fn end_time(t: &Timestamp) -> Option<NaiveTime> {
    match &t.when {
        When::At(m) => m.until,
        When::Range(_, b) => b.time,
        When::Diary(_) => None,
    }
}

/// `t` running until `day`, or back to one day.
pub fn with_end_date(t: &Timestamp, day: Option<NaiveDate>) -> Timestamp {
    let mut t = t.clone();
    t.when = match (t.when, day) {
        (When::At(m), Some(day)) if day > m.date => When::Range(
            Moment { until: None, ..m },
            Moment {
                date: day,
                time: m.until,
                until: None,
            },
        ),
        (When::Range(a, b), Some(day)) if day >= a.date => {
            When::Range(a, Moment { date: day, ..b })
        }
        (When::Range(a, b), _) => When::At(Moment {
            until: b.time.filter(|e| a.time.is_some_and(|s| *e >= s)),
            ..a
        }),
        (when, _) => when,
    };
    t
}

/// `t` ending at `time`, or with no end time.
pub fn with_end_time(t: &Timestamp, time: Option<NaiveTime>) -> Timestamp {
    let mut t = t.clone();
    match &mut t.when {
        When::At(m) if m.time.is_some() => m.until = time,
        When::Range(_, b) => b.time = time,
        _ => {}
    }
    t
}

/// Does `t` end before it starts, like `11:30-01:00`?
pub fn ends_early(t: &Timestamp) -> bool {
    match &t.when {
        When::At(m) => m.time.zip(m.until).is_some_and(|(a, b)| b < a),
        When::Range(a, b) => {
            b.date < a.date || (b.date == a.date && a.time.zip(b.time).is_some_and(|(x, y)| y < x))
        }
        When::Diary(_) => false,
    }
}

/// Is `t` at 00:00, the very start of its day?
pub fn at_midnight(t: &Timestamp) -> bool {
    time_of(t) == Some(NaiveTime::MIN)
}

/// A short line on what looks wrong with `t`, a deadline if `deadline`.
pub fn warning(t: &Timestamp, deadline: bool) -> Option<&'static str> {
    if ends_early(t) {
        Some("Ends before it starts")
    } else if deadline && at_midnight(t) {
        Some("Due at 00:00, the start of the day")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> Timestamp {
        let doc = org_syntax::parse(&format!("{s}\n"));
        let r = org_edit::text(&doc.blocks[0]).unwrap().clone();
        match r.atoms.into_iter().next().unwrap().kind {
            org_model::AtomKind::Timestamp(t) => t,
            _ => panic!("not a timestamp"),
        }
    }

    fn org(t: &Timestamp) -> String {
        org_syntax::write_timestamp(t)
    }

    #[test]
    fn warns_of_an_end_before_the_start() {
        assert!(ends_early(&at("<2026-11-28 Sat 11:30-01:00>")));
        assert!(!ends_early(&at("<2026-11-28 Sat 10:00-11:30>")));
        assert!(!ends_early(&at("<2026-11-28 Sat 10:00-10:00>")));
        assert!(!ends_early(&at("<2026-11-28 Sat>")));
        assert!(ends_early(&at("<2026-11-28 Sat>--<2026-11-26 Thu>")));
        assert!(ends_early(&at(
            "<2026-11-28 Sat 12:00>--<2026-11-28 Sat 09:00>"
        )));
        assert!(!ends_early(&at(
            "<2026-11-28 Sat 12:00>--<2026-11-29 Sun 09:00>"
        )));
        assert_eq!(
            warning(&at("<2026-11-28 Sat 11:30-01:00>"), false),
            Some("Ends before it starts")
        );
    }

    #[test]
    fn warns_of_a_deadline_at_midnight() {
        let t = at("<2026-11-28 Sat 00:00>");
        assert!(at_midnight(&t));
        assert!(warning(&t, true).is_some());
        assert_eq!(warning(&t, false), None, "only a deadline");
        assert_eq!(warning(&at("<2026-11-28 Sat>"), true), None);
        assert_eq!(warning(&at("<2026-11-28 Sat 00:01>"), true), None);
    }

    #[test]
    fn ends_make_and_undo_ranges() {
        let t = at("<2026-11-28 Sat 10:00-11:30>");
        let d = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let r = with_end_date(&t, Some(d));
        assert_eq!(org(&r), "<2026-11-28 Sat 10:00>--<2026-11-30 Mon 11:30>");
        assert_eq!(
            org(&with_end_date(&r, None)),
            "<2026-11-28 Sat 10:00-11:30>"
        );
        let noon = NaiveTime::from_hms_opt(12, 0, 0);
        assert_eq!(
            org(&with_end_time(&t, noon)),
            "<2026-11-28 Sat 10:00-12:00>"
        );
        assert_eq!(org(&with_end_time(&t, None)), "<2026-11-28 Sat 10:00>");
        assert_eq!(
            org(&with_date(
                &r,
                NaiveDate::from_ymd_opt(2026, 11, 27).unwrap()
            )),
            "<2026-11-27 Fri 10:00>--<2026-11-30 Mon 11:30>",
            "the start moves alone"
        );
    }

    #[test]
    fn dropping_an_end_date_drops_an_end_time_before_the_start() {
        let t = at("<2026-11-28 Sat 10:00>--<2026-11-30 Mon 09:00>");
        assert_eq!(org(&with_end_date(&t, None)), "<2026-11-28 Sat 10:00>");
    }
}
