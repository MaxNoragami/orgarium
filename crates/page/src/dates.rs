//! How timestamps read on the page.
use chrono::{Datelike, NaiveDate};
use org_model::{Moment, RepeatKind, Repeater, Timestamp, Unit, When};

fn day(date: NaiveDate, today: NaiveDate) -> String {
    match (date - today).num_days() {
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        -1 => "Yesterday".into(),
        _ if date.year() == today.year() => {
            format!("{} {}", date.format("%a"), date.format("%-d %b"))
        }
        _ => format!("{} {}", date.format("%a"), date.format("%-d %b %Y")),
    }
}

pub fn moment(m: &Moment, today: NaiveDate) -> String {
    let mut s = day(m.date, today);
    if let Some(t) = m.time {
        s.push_str(&t.format(" %H:%M").to_string());
        if let Some(u) = m.until {
            s.push_str(&u.format("–%H:%M").to_string());
        }
    }
    s
}

pub fn unit(u: Unit, n: u32) -> String {
    let name = match u {
        Unit::Hour => "hour",
        Unit::Day => "day",
        Unit::Week => "week",
        Unit::Month => "month",
        Unit::Year => "year",
    };
    if n == 1 {
        name.into()
    } else {
        format!("{n} {name}s")
    }
}

pub fn repeat(r: &Repeater) -> String {
    let every = match (r.value, r.unit) {
        (1, Unit::Hour) => "hourly".into(),
        (1, Unit::Day) => "daily".into(),
        (1, Unit::Week) => "weekly".into(),
        (1, Unit::Month) => "monthly".into(),
        (1, Unit::Year) => "yearly".into(),
        (n, u) => format!("every {}", unit(u, n)),
    };
    let from = match r.kind {
        RepeatKind::Restart => " from done",
        _ => "",
    };
    format!("↻ {every}{from}")
}

/// A label in two parts, as org-modern splits a timestamp: the day (or
/// days), and the time with any repeat and reminder.
pub fn parts(t: &Timestamp, today: NaiveDate) -> (String, String) {
    let time = |m: &Moment| {
        m.time.map_or_else(String::new, |t| {
            let mut s = t.format("%H:%M").to_string();
            if let Some(u) = m.until {
                s.push_str(&u.format("–%H:%M").to_string());
            }
            s
        })
    };
    let (head, mut tail) = match &t.when {
        When::At(m) => (day(m.date, today), time(m)),
        When::Range(a, b) if a.date == b.date => {
            let mut s = time(a);
            if let Some(end) = b.time {
                s.push_str(&end.format("–%H:%M").to_string());
            }
            (day(a.date, today), s)
        }
        When::Range(a, b) => (
            format!("{} → {}", moment(a, today), moment(b, today)),
            String::new(),
        ),
        When::Diary(sexp) => (format!("↻ {}", sexp.trim()), String::new()),
    };
    let mut add = |s: String| {
        if !tail.is_empty() {
            tail.push(' ');
        }
        tail.push_str(&s);
    };
    if let Some(r) = &t.repeater {
        add(repeat(r));
    }
    if let Some(w) = &t.warning {
        // Short, in Org's own terms: shown two days before is `-2d`.
        add(format!("−{}{}", w.value, w.unit.as_char()));
    }
    (head, tail)
}

/// A compact, readable label, e.g. `Thu 29 May 23:00 ↻ weekly`.
pub fn label(t: &Timestamp, today: NaiveDate) -> String {
    let mut s = match &t.when {
        When::At(m) => moment(m, today),
        When::Range(a, b) if a.date == b.date => {
            let mut s = moment(a, today);
            if let Some(end) = b.time {
                s.push_str(&end.format("–%H:%M").to_string());
            }
            s
        }
        When::Range(a, b) => format!("{} → {}", moment(a, today), moment(b, today)),
        When::Diary(sexp) => format!("↻ {}", sexp.trim()),
    };
    if let Some(r) = &t.repeater {
        s.push(' ');
        s.push_str(&repeat(r));
    }
    if let Some(w) = &t.warning {
        s.push_str(&format!(" · {} before", unit(w.unit, w.value)));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp(s: &str) -> Timestamp {
        org_syntax::parse_timestamp(s).unwrap().0
    }

    #[test]
    fn labels() {
        let today = NaiveDate::from_ymd_opt(2025, 5, 28).unwrap();
        assert_eq!(
            label(&stamp("<2025-05-29 Thu 23:00>"), today),
            "Tomorrow 23:00"
        );
        assert_eq!(
            label(&stamp("<2025-06-02 Mon 08:00-09:30 +1w>"), today),
            "Mon 2 Jun 08:00–09:30 ↻ weekly"
        );
        assert_eq!(
            label(&stamp("<2024-11-27 Wed 13:30 +2w -3d>"), today),
            "Wed 27 Nov 2024 13:30 ↻ every 2 weeks · 3 days before"
        );
        assert_eq!(label(&stamp("[2025-05-28 Wed]"), today), "Today");
        assert_eq!(
            label(&stamp("<2025-01-06 Mon .+2d/3d>"), today),
            "Mon 6 Jan ↻ every 2 days from done"
        );
    }
}
