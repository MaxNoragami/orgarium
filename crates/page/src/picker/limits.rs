//! How far each end of a date may go: the start no later than the end,
//! the end no earlier than the start, both inclusive. A date that already
//! ends before its start keeps only the values that give it back as it was.
use super::stamp::*;
use chrono::{NaiveDate, NaiveTime, Timelike};
use org_model::{Timestamp, When};

/// `t` with the start's day, or the end's, moved to `d`.
pub(crate) fn with_day(t: &Timestamp, end: bool, d: NaiveDate) -> Timestamp {
    match end {
        true => with_end_date(t, Some(d)),
        false => with_date(t, d),
    }
}

/// `t` with the start's time, or the end's, moved to `h`.
pub(crate) fn with_hour(t: &Timestamp, end: bool, h: NaiveTime) -> Timestamp {
    match end {
        true => with_end_time(t, Some(h)),
        false => with_time(t, h),
    }
}

/// Is `moved` in order, or the date as it was opened?
pub(crate) fn fits(moved: &Timestamp, base: &Timestamp) -> bool {
    !ends_early(moved) || moved == base
}

/// Can the start, or the end, of `t` take day `d`? An added end date is a
/// later day.
pub(crate) fn allows_day(t: &Timestamp, base: &Timestamp, end: bool, d: NaiveDate) -> bool {
    let added = end && end_date(t).is_none();
    if added && date_of(t).is_none_or(|s| d <= s) {
        return false;
    }
    fits(&with_day(t, end, d), base)
}

/// Can the start, or the end, of `t` take time `h`?
pub(crate) fn allows_time(t: &Timestamp, base: &Timestamp, end: bool, h: NaiveTime) -> bool {
    fits(&with_hour(t, end, h), base)
}

/// The times the other end leaves on the same day, inclusive.
fn bounds(t: &Timestamp, end: bool) -> (Option<NaiveTime>, Option<NaiveTime>) {
    let same_day = match &t.when {
        When::At(_) => true,
        When::Range(a, b) => a.date == b.date,
        When::Diary(_) => false,
    };
    match (end, same_day) {
        (true, true) => (time_of(t), None),
        (false, true) => (None, end_time(t)),
        _ => (None, None),
    }
}

/// The time the start, or the end, takes when `h` is proposed: `h` if it
/// fits; the end's original time if `h` is in its hour, so an hour open
/// only for it takes its exact time; else the nearest time that fits.
pub(crate) fn clamp(t: &Timestamp, base: &Timestamp, end: bool, h: NaiveTime) -> Option<NaiveTime> {
    let fits = |h: NaiveTime| allows_time(t, base, end, h);
    if fits(h) {
        return Some(h);
    }
    let own = if end { end_time(base) } else { time_of(base) };
    if let Some(own) = own.filter(|o| o.hour() == h.hour() && fits(*o)) {
        return Some(own);
    }
    let (lo, hi) = bounds(t, end);
    let c = lo.map_or(h, |lo| h.max(lo));
    let c = hi.map_or(c, |hi| c.min(hi));
    fits(c).then_some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> Timestamp {
        org_syntax::parse_timestamp(s).expect("a timestamp").0
    }

    fn hm(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    fn ymd(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
    }

    /// The days from the 1st to the 9th that the start or end may take.
    fn days(t: &Timestamp, end: bool) -> Vec<u32> {
        (1..10).filter(|d| allows_day(t, t, end, ymd(*d))).collect()
    }

    #[test]
    fn times_are_bounded_by_the_other_end_inclusive_and_never_wrap() {
        let t = at("<2026-12-01 Tue 10:00-11:30>");
        assert!(allows_time(&t, &t, false, hm(11, 30)));
        assert!(!allows_time(&t, &t, false, hm(11, 31)));
        assert!(allows_time(&t, &t, true, hm(10, 0)));
        assert!(!allows_time(&t, &t, true, hm(9, 59)));
        let t = at("<2026-12-01 Tue 00:00-00:00>");
        assert_eq!(clamp(&t, &t, false, hm(23, 59)), Some(hm(0, 0)), "no wrap");
        let t = at("<2026-12-01 Tue 23:59-23:59>");
        assert_eq!(clamp(&t, &t, true, hm(0, 0)), Some(hm(23, 59)), "no wrap");
    }

    #[test]
    fn the_end_may_take_the_start_day_when_times_allow() {
        let t = at("<2026-12-01 Tue>--<2026-12-04 Fri>");
        assert_eq!(days(&t, true), (1..10).collect::<Vec<_>>());
        assert_eq!(days(&t, false), [1, 2, 3, 4]);
        let t = at("<2026-12-01 Tue 10:00>--<2026-12-03 Thu 11:30>");
        assert_eq!(days(&t, true)[0], 1);
        let t = at("<2026-12-01 Tue 12:00>--<2026-12-03 Thu 09:00>");
        assert_eq!(days(&t, true)[0], 2, "09:00 is before 12:00");
        assert_eq!(days(&t, false), [1, 2]);
        let t = at("<2026-12-03 Thu 10:00>");
        assert_eq!(days(&t, true)[0], 4, "an added end date is a later day");
    }

    #[test]
    fn a_stamp_that_ends_early_keeps_only_its_own_values() {
        let t = at("<2026-12-04 Fri>--<2026-12-01 Tue>");
        assert_eq!(days(&t, false), [1, 4], "its own start, or one in order");
        assert_eq!(days(&t, true), [1, 4, 5, 6, 7, 8, 9]);
        let moved = with_end_date(&t, Some(ymd(5)));
        let starts: Vec<u32> = (1..10)
            .filter(|d| allows_day(&moved, &t, false, ymd(*d)))
            .collect();
        assert_eq!(
            starts,
            [1, 2, 3, 4, 5],
            "with a new end, only days up to it"
        );
        let t = at("<2026-12-01 Tue 11:30-10:00>");
        assert_eq!(
            days(&t, false),
            [1],
            "no other day while the times are reversed"
        );
        assert!(allows_time(&t, &t, false, hm(11, 30)));
        assert!(!allows_time(&t, &t, false, hm(11, 0)));
        assert!(allows_time(&t, &t, false, hm(10, 0)));
        assert!(allows_time(&t, &t, true, hm(10, 0)));
    }

    #[test]
    fn an_hour_open_only_for_the_original_takes_its_exact_time() {
        let base = at("<2026-12-01 Tue 11:00-10:00>");
        let t = with_end_time(&base, Some(hm(11, 30)));
        assert_eq!(clamp(&t, &base, true, hm(10, 30)), Some(hm(10, 0)));
        assert_eq!(clamp(&t, &base, true, hm(9, 30)), Some(hm(11, 0)));
    }
}
