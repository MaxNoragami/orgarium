//! Org timestamps: `<2024-11-25 Mon 08:00-09:30 +1w -2d>`, `[…]`, ranges
//! `<a>--<b>` and diary sexps `<%%(…)>`.
use chrono::{Datelike, NaiveDate, NaiveTime, Weekday};
use org_model::{Moment, RepeatKind, Repeater, Timestamp, Unit, Warning, When};

/// Parse a timestamp at the start of `s`. Returns it and its byte length.
pub fn parse(s: &str) -> Option<(Timestamp, usize)> {
    let (first, len, active) = single(s)?;
    if let Some(rest) = s[len..].strip_prefix("--")
        && let Some((second, len2, active2)) = single(rest)
        && active2 == active
        && let (When::At(a), When::At(b)) = (&first.when, &second.when)
    {
        let stamp = Timestamp {
            active,
            when: When::Range(*a, *b),
            repeater: first.repeater,
            warning: first.warning,
        };
        return Some((stamp, len + 2 + len2));
    }
    Some((first, len))
}

fn single(s: &str) -> Option<(Timestamp, usize, bool)> {
    let (active, close) = match s.as_bytes().first()? {
        b'<' => (true, '>'),
        b'[' => (false, ']'),
        _ => return None,
    };
    let stop: &[char] = if s.starts_with("<%%") {
        &['>', '\n']
    } else {
        &[close, '\n', '<', '[']
    };
    let end = s[1..].find(stop)? + 1;
    if !s[end..].starts_with(close) {
        return None;
    }
    let inner = &s[1..end];
    if active && let Some(sexp) = inner.strip_prefix("%%") {
        let body = sexp.strip_prefix('(')?;
        if !body.chars().skip(1).any(|c| c == ')') {
            return None;
        }
        let stamp = Timestamp {
            active,
            when: When::Diary(sexp.to_owned()),
            repeater: None,
            warning: None,
        };
        return Some((stamp, end + 1, active));
    }
    let stamp = inner_parts(inner, active)?;
    Some((stamp, end + 1, active))
}

fn inner_parts(inner: &str, active: bool) -> Option<Timestamp> {
    let date = inner.get(..10)?;
    let b = date.as_bytes();
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    if !(digits(0..4) && b[4] == b'-' && digits(5..7) && b[7] == b'-' && digits(8..10)) {
        return None;
    }
    let date = NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?;
    let rest = &inner[10..];
    if !(rest.is_empty() || rest.starts_with(' ')) {
        return None;
    }
    let mut moment = Moment {
        date,
        time: None,
        until: None,
    };
    let (mut repeater, mut warning) = (None, None);
    for (i, token) in rest.split_whitespace().enumerate() {
        if let Some((t, u)) = time_token(token) {
            moment.time = Some(t);
            moment.until = u;
        } else if let Some(r) = repeater_token(token) {
            repeater = Some(r);
        } else if let Some(w) = warning_token(token) {
            warning = Some(w);
        } else if i == 0 && !token.contains(|c: char| c.is_ascii_digit()) {
            // Day name; derived from the date when written.
        } else {
            return None;
        }
    }
    Some(Timestamp {
        active,
        when: When::At(moment),
        repeater,
        warning,
    })
}

fn clock(s: &str) -> Option<NaiveTime> {
    let (h, m) = s.split_once(':')?;
    if h.is_empty() || h.len() > 2 || m.len() != 2 {
        return None;
    }
    NaiveTime::from_hms_opt(h.parse().ok()?, m.parse().ok()?, 0)
}

fn time_token(t: &str) -> Option<(NaiveTime, Option<NaiveTime>)> {
    match t.split_once('-') {
        Some((a, b)) => Some((clock(a)?, Some(clock(b)?))),
        None => Some((clock(t)?, None)),
    }
}

fn amount(s: &str) -> Option<(u32, Unit)> {
    let unit = Unit::from_char(s.chars().last()?)?;
    let digits = &s[..s.len() - 1];
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((digits.parse().ok()?, unit))
}

fn repeater_token(t: &str) -> Option<Repeater> {
    let (kind, rest) = if let Some(r) = t.strip_prefix("++") {
        (RepeatKind::CatchUp, r)
    } else if let Some(r) = t.strip_prefix(".+") {
        (RepeatKind::Restart, r)
    } else {
        (RepeatKind::Cumulate, t.strip_prefix('+')?)
    };
    let (main, deadline) = match rest.split_once('/') {
        Some((a, b)) => (a, Some(amount(b)?)),
        None => (rest, None),
    };
    let (value, unit) = amount(main)?;
    Some(Repeater {
        kind,
        value,
        unit,
        deadline,
    })
}

fn warning_token(t: &str) -> Option<Warning> {
    let (first_only, rest) = match t.strip_prefix("--") {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('-')?),
    };
    let (value, unit) = amount(rest)?;
    Some(Warning {
        first_only,
        value,
        unit,
    })
}

fn day_name(d: NaiveDate) -> &'static str {
    match d.weekday() {
        Weekday::Mon => "Mon",
        Weekday::Tue => "Tue",
        Weekday::Wed => "Wed",
        Weekday::Thu => "Thu",
        Weekday::Fri => "Fri",
        Weekday::Sat => "Sat",
        Weekday::Sun => "Sun",
    }
}

fn moment(m: &Moment, out: &mut String) {
    out.push_str(&format!(
        "{} {}",
        m.date.format("%Y-%m-%d"),
        day_name(m.date)
    ));
    if let Some(t) = m.time {
        out.push_str(&t.format(" %H:%M").to_string());
        if let Some(u) = m.until {
            out.push_str(&u.format("-%H:%M").to_string());
        }
    }
}

fn suffix(t: &Timestamp, out: &mut String) {
    if let Some(r) = &t.repeater {
        let mark = match r.kind {
            RepeatKind::Cumulate => "+",
            RepeatKind::CatchUp => "++",
            RepeatKind::Restart => ".+",
        };
        out.push_str(&format!(" {mark}{}{}", r.value, r.unit.as_char()));
        if let Some((v, u)) = r.deadline {
            out.push_str(&format!("/{v}{}", u.as_char()));
        }
    }
    if let Some(w) = &t.warning {
        let mark = if w.first_only { "--" } else { "-" };
        out.push_str(&format!(" {mark}{}{}", w.value, w.unit.as_char()));
    }
}

pub fn write(t: &Timestamp) -> String {
    let (open, close) = if t.active { ('<', '>') } else { ('[', ']') };
    let mut out = String::new();
    out.push(open);
    match &t.when {
        When::Diary(sexp) => {
            out.push_str("%%");
            out.push_str(sexp);
        }
        When::At(m) => {
            moment(m, &mut out);
            suffix(t, &mut out);
        }
        When::Range(a, b) => {
            moment(a, &mut out);
            suffix(t, &mut out);
            out.push(close);
            out.push_str("--");
            out.push(open);
            moment(b, &mut out);
        }
    }
    out.push(close);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diary_expression_without_an_opener_is_text() {
        assert!(parse("<%%é>").is_none());
        assert!(parse("<%%字)>").is_none());
    }

    fn round(s: &str) {
        let (t, len) = parse(s).unwrap_or_else(|| panic!("no timestamp in {s}"));
        assert_eq!(len, s.len(), "{s}");
        assert_eq!(write(&t), s);
    }

    #[test]
    fn every_kind_round_trips() {
        for s in [
            "<2024-11-25 Mon>",
            "[2024-12-03 Tue 23:47]",
            "<2024-11-25 Mon 08:00-09:30 +1w>",
            "<2025-05-28 Wed 23:00 -3d>",
            "<2025-01-06 Mon ++1w --2d>",
            "<2025-01-06 Mon .+2d/3d>",
            "<2025-01-06 Mon 10:00>--<2025-01-08 Wed 12:00>",
            "[2025-01-06 Mon]--[2025-01-07 Tue]",
            "<%%(diary-float t 4 2)>",
            "<2025-01-06 Mon 09:00 +1y>",
        ] {
            round(s);
        }
    }

    #[test]
    fn rejects_non_timestamps() {
        assert!(parse("[fn:1]").is_none());
        assert!(parse("<2024-13-45 Mon>").is_none());
        assert!(parse("[2024-11-25 Mon] and").is_some_and(|(_, l)| l == 16));
    }
}
