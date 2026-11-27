//! Typed dates, in the spirit of Org's `org-read-date`.
//!
//! `today`, `tomorrow`, `fri`, `+3d`, `-1w`, `2025-05-29`, `05-29`, `29`,
//! then a time `14:00` or range `14:00-15:30`. After a date, `+1w` (also
//! `++1w`, `.+1w`) adds a repeater and `-3d` (`--3d`) a warning, in the
//! order they appear in an Org timestamp.
use chrono::{Datelike, Days, Months, NaiveDate, NaiveTime, Weekday};
use org_model::{Moment, RepeatKind, Repeater, Timestamp, Unit, Warning, When};

fn amount(s: &str) -> Option<(u32, Unit)> {
    let unit = match s.chars().last()? {
        c if c.is_ascii_digit() => Unit::Day,
        c => Unit::from_char(c)?,
    };
    let digits = s.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    Some((digits.parse().ok()?, unit))
}

fn shift(date: NaiveDate, n: u32, unit: Unit, back: bool) -> Option<NaiveDate> {
    match (unit, back) {
        (Unit::Hour | Unit::Day, false) => date.checked_add_days(Days::new(n.into())),
        (Unit::Hour | Unit::Day, true) => date.checked_sub_days(Days::new(n.into())),
        (Unit::Week, false) => date.checked_add_days(Days::new(7 * u64::from(n))),
        (Unit::Week, true) => date.checked_sub_days(Days::new(7 * u64::from(n))),
        (Unit::Month, false) => date.checked_add_months(Months::new(n)),
        (Unit::Month, true) => date.checked_sub_months(Months::new(n)),
        (Unit::Year, false) => date.checked_add_months(Months::new(12 * n)),
        (Unit::Year, true) => date.checked_sub_months(Months::new(12 * n)),
    }
}

fn weekday(s: &str) -> Option<Weekday> {
    let s = s.to_ascii_lowercase();
    let days = [
        ("mon", Weekday::Mon),
        ("tue", Weekday::Tue),
        ("wed", Weekday::Wed),
        ("thu", Weekday::Thu),
        ("fri", Weekday::Fri),
        ("sat", Weekday::Sat),
        ("sun", Weekday::Sun),
    ];
    days.iter()
        .find(|(name, _)| s.len() >= 3 && name.starts_with(&s[..3]))
        .map(|(_, d)| *d)
}

fn clock(s: &str) -> Option<NaiveTime> {
    let (h, m) = match s.split_once(':') {
        Some(hm) => hm,
        None => (s.strip_suffix('h')?, "0"),
    };
    NaiveTime::from_hms_opt(h.parse().ok()?, m.parse().ok()?, 0)
}

/// A date on its own: absolute, relative to today, or a weekday.
fn date_token(t: &str, today: NaiveDate) -> Option<NaiveDate> {
    match t.to_ascii_lowercase().as_str() {
        "today" | "." => return Some(today),
        "tomorrow" | "tom" => return today.succ_opt(),
        "yesterday" => return today.pred_opt(),
        _ => {}
    }
    if let Some(rest) = t.strip_prefix('+') {
        let (n, u) = amount(rest)?;
        return shift(today, n, u, false);
    }
    if let Some(rest) = t.strip_prefix('-') {
        let (n, u) = amount(rest)?;
        return shift(today, n, u, true);
    }
    if let Some(d) = weekday(t) {
        let ahead = (7 + d.num_days_from_monday() - today.weekday().num_days_from_monday()) % 7;
        return today.checked_add_days(Days::new(ahead.into()));
    }
    let parts: Vec<&str> = t.split('-').collect();
    let num = |s: &str| s.parse::<u32>().ok();
    match parts[..] {
        [y, m, d] => NaiveDate::from_ymd_opt(y.parse().ok()?, num(m)?, num(d)?),
        [m, d] => {
            let date = NaiveDate::from_ymd_opt(today.year(), num(m)?, num(d)?)?;
            Some(if date < today {
                date.with_year(today.year() + 1)?
            } else {
                date
            })
        }
        [d] => {
            let date = today.with_day(num(d)?)?;
            Some(if date < today {
                date.checked_add_months(Months::new(1))?
            } else {
                date
            })
        }
        _ => None,
    }
}

/// Read `input` as a timestamp. Parts not mentioned keep `base`'s values
/// (time, repeater, warning, active); a new date without a time keeps the
/// old time.
pub fn read_date(input: &str, base: &Timestamp, today: NaiveDate) -> Option<Timestamp> {
    let mut stamp = base.clone();
    let (mut date, mut time, mut until) = match &base.when {
        When::At(m) | When::Range(m, _) => (m.date, m.time, m.until),
        When::Diary(_) => (today, None, None),
    };
    let mut dated = false;
    for t in input.split_whitespace() {
        if let Some((a, b)) = t
            .split_once('-')
            .filter(|(a, _)| a.contains(':') || a.ends_with('h'))
            && let (Some(a), Some(b)) = (clock(a), clock(b))
        {
            (time, until) = (Some(a), Some(b));
            continue;
        }
        if let Some(c) = clock(t).filter(|_| t.contains(':') || t.ends_with('h')) {
            (time, until) = (Some(c), None);
            continue;
        }
        if dated {
            let repeat = [
                ("++", RepeatKind::CatchUp),
                (".+", RepeatKind::Restart),
                ("+", RepeatKind::Cumulate),
            ]
            .into_iter()
            .find_map(|(p, k)| t.strip_prefix(p).map(|r| (k, r)));
            if let Some((kind, rest)) = repeat {
                let (value, unit) = amount(rest)?;
                stamp.repeater = Some(Repeater {
                    kind,
                    value,
                    unit,
                    deadline: None,
                });
                continue;
            }
            if let Some(rest) = t.strip_prefix('-') {
                let (first_only, rest) = match rest.strip_prefix('-') {
                    Some(r) => (true, r),
                    None => (false, rest),
                };
                let (value, unit) = amount(rest)?;
                stamp.warning = Some(Warning {
                    first_only,
                    value,
                    unit,
                });
                continue;
            }
        }
        date = date_token(t, today)?;
        dated = true;
    }
    stamp.when = When::At(Moment { date, time, until });
    Some(stamp)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Timestamp {
        org_syntax::parse_timestamp("<2025-05-28 Wed 23:00>")
            .unwrap()
            .0
    }

    fn read(s: &str) -> String {
        let today = NaiveDate::from_ymd_opt(2025, 5, 28).unwrap();
        read_date(s, &base(), today)
            .map(|t| org_syntax::write_timestamp(&t))
            .unwrap_or_default()
    }

    #[test]
    fn reads_org_style_dates() {
        assert_eq!(read("tomorrow"), "<2025-05-29 Thu 23:00>");
        assert_eq!(read("+3d"), "<2025-05-31 Sat 23:00>");
        assert_eq!(read("fri 14:00"), "<2025-05-30 Fri 14:00>");
        assert_eq!(read("wed"), "<2025-05-28 Wed 23:00>");
        assert_eq!(
            read("2025-06-02 08:00-09:30 +1w"),
            "<2025-06-02 Mon 08:00-09:30 +1w>"
        );
        assert_eq!(read("05-01"), "<2026-05-01 Fri 23:00>");
        assert_eq!(read("30 -2d"), "<2025-05-30 Fri 23:00 -2d>");
        assert_eq!(read("9:30"), "<2025-05-28 Wed 09:30>");
        assert_eq!(read("tue .+2w"), "<2025-06-03 Tue 23:00 .+2w>");
        assert_eq!(read("nonsense"), "");
    }
}
