//! How far each end of a date may go: the start no later than the end,
//! the end no earlier than the start, both inclusive.
use crate::stamp::*;
use chrono::{Days, NaiveDate, NaiveTime};
use org_model::Timestamp;

/// The days and the times the end being edited may take, inclusive.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Limits {
    pub days: (Option<NaiveDate>, Option<NaiveDate>),
    pub times: (Option<NaiveTime>, Option<NaiveTime>),
}

/// The limits for the start of `t`, or its end if `end`.
pub(crate) fn limits(t: &Timestamp, end: bool) -> Limits {
    let (start, last) = (date_of(t), end_date(t));
    let day = |d: NaiveDate, moved: Timestamp, back: bool| match ends_early(&moved) {
        false => Some(d),
        true if back => d.checked_sub_days(Days::new(1)),
        true => d.checked_add_days(Days::new(1)),
    };
    // An added end date is a later day; a same-day end is an end time.
    let first = |s: NaiveDate| match last {
        Some(_) => day(s, with_end_date(t, Some(s)), false),
        None => s.checked_add_days(Days::new(1)),
    };
    let days = if end {
        (start.and_then(first), None)
    } else {
        (None, last.and_then(|e| day(e, with_date(t, e), true)))
    };
    let same_day = last.is_none_or(|e| Some(e) == start);
    let times = match (end, time_of(t), end_time(t)) {
        (true, Some(from), _) if same_day => (Some(from), None),
        (false, _, Some(until)) if same_day => (None, Some(until)),
        _ => (None, None),
    };
    Limits { days, times }
}

/// The original day and time of the end being edited, if picking them
/// gives back the original stamp: the one way to keep an end before its start.
pub(crate) fn keeps(
    t: &Timestamp,
    base: &Timestamp,
    end: bool,
) -> (Option<NaiveDate>, Option<NaiveTime>) {
    let (day, time) = match end {
        true => (end_date(base), end_time(base)),
        false => (date_of(base), time_of(base)),
    };
    let day = day.filter(|d| match end {
        true => with_end_date(t, Some(*d)) == *base,
        false => with_date(t, *d) == *base,
    });
    let time = time.filter(|h| match end {
        true => with_end_time(t, Some(*h)) == *base,
        false => with_time(t, Some(*h)) == *base,
    });
    (day, time)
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

    fn hm(h: u32, m: u32) -> Option<NaiveTime> {
        NaiveTime::from_hms_opt(h, m, 0)
    }

    fn ymd(d: u32) -> Option<NaiveDate> {
        NaiveDate::from_ymd_opt(2026, 12, d)
    }

    #[test]
    fn times_are_bounded_by_the_other_end_inclusive_and_never_wrap() {
        let t = at("<2026-12-01 Tue 10:00-11:30>");
        assert_eq!(limits(&t, false).times, (None, hm(11, 30)));
        assert_eq!(limits(&t, true).times, (hm(10, 0), None));
        let t = at("<2026-12-01 Tue 00:00-00:00>");
        assert_eq!(
            limits(&t, false).times,
            (None, hm(0, 0)),
            "no wrap to 23:59"
        );
        let t = at("<2026-12-01 Tue 23:59-23:59>");
        assert_eq!(
            limits(&t, true).times,
            (hm(23, 59), None),
            "no wrap to 00:00"
        );
    }

    #[test]
    fn the_end_may_take_the_start_day_when_times_allow() {
        let t = at("<2026-12-01 Tue>--<2026-12-04 Fri>");
        assert_eq!(limits(&t, true).days, (ymd(1), None));
        assert_eq!(limits(&t, false).days, (None, ymd(4)));
        let t = at("<2026-12-01 Tue 10:00>--<2026-12-03 Thu 11:30>");
        assert_eq!(limits(&t, true).days, (ymd(1), None));
        let t = at("<2026-12-01 Tue 12:00>--<2026-12-03 Thu 09:00>");
        assert_eq!(
            limits(&t, true).days,
            (ymd(2), None),
            "09:00 is before 12:00"
        );
        assert_eq!(limits(&t, false).days, (None, ymd(2)));
    }

    #[test]
    fn a_stamp_that_ends_early_keeps_only_its_own_values() {
        let t = at("<2026-12-04 Fri>--<2026-12-01 Tue>");
        assert_eq!(limits(&t, false).days, (None, ymd(1)));
        assert_eq!(keeps(&t, &t, false), (ymd(4), None));
        assert_eq!(keeps(&t, &t, true), (ymd(1), None));
        let moved = with_end_date(&t, ymd(2));
        assert_eq!(keeps(&moved, &t, false), (None, None), "not with a new end");
        let t = at("<2026-12-01 Tue 11:30-10:00>");
        assert_eq!(limits(&t, false).times, (None, hm(10, 0)));
        assert_eq!(keeps(&t, &t, false).1, hm(11, 30));
        assert_eq!(keeps(&t, &t, true).1, hm(10, 0));
    }
}
