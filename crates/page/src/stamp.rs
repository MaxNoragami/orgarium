//! Reading and changing the parts of a timestamp the picker edits: the
//! date, the time, and the end of a range.
use chrono::{NaiveDate, NaiveTime};
use folio_doc::{Moment, Timestamp, When};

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
        (When::Range(a, b), Some(day)) if day > a.date => When::Range(a, Moment { date: day, ..b }),
        (When::Range(a, b), _) => When::At(Moment {
            until: b.time.filter(|_| a.time.is_some()),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> Timestamp {
        let doc = folio_org::parse(&format!("{s}\n"));
        let r = folio_edit::text(&doc.blocks[0]).unwrap().clone();
        match r.atoms.into_iter().next().unwrap().kind {
            folio_doc::AtomKind::Timestamp(t) => t,
            _ => panic!("not a timestamp"),
        }
    }

    fn org(t: &Timestamp) -> String {
        folio_org::write_timestamp(t)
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
                NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()
            )),
            "<2026-12-01 Tue 10:00>--<2026-12-03 Thu 11:30>",
            "a range keeps its length"
        );
    }
}
