use chrono::{Datelike, NaiveDate, NaiveTime, TimeDelta, Timelike};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Hour,
    Day,
    Week,
    Month,
    Year,
}

impl Unit {
    pub fn from_char(c: char) -> Option<Self> {
        Some(match c {
            'h' => Self::Hour,
            'd' => Self::Day,
            'w' => Self::Week,
            'm' => Self::Month,
            'y' => Self::Year,
            _ => return None,
        })
    }

    pub fn as_char(self) -> char {
        match self {
            Self::Hour => 'h',
            Self::Day => 'd',
            Self::Week => 'w',
            Self::Month => 'm',
            Self::Year => 'y',
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepeatKind {
    /// `+`: shift by the interval once.
    Cumulate,
    /// `++`: shift until in the future, keeping the weekday.
    CatchUp,
    /// `.+`: shift from today.
    Restart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Repeater {
    pub kind: RepeatKind,
    pub value: u32,
    pub unit: Unit,
    /// Habit deadline, e.g. the `3d` in `.+2d/3d`.
    pub deadline: Option<(u32, Unit)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Warning {
    /// `--`: applies to the first occurrence only.
    pub first_only: bool,
    pub value: u32,
    pub unit: Unit,
}

/// One date with an optional time or same-day time range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    pub date: NaiveDate,
    pub time: Option<NaiveTime>,
    pub until: Option<NaiveTime>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum When {
    At(Moment),
    /// `<a>--<b>`
    Range(Moment, Moment),
    /// `<%%(sexp)>`, with any text after the sexp.
    Diary(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timestamp {
    pub active: bool,
    pub when: When,
    pub repeater: Option<Repeater>,
    pub warning: Option<Warning>,
}

/// Shift `t` by `delta` minutes, wrapping around midnight as `org-modify-ts-extra` does.
fn shift_minutes(t: NaiveTime, delta: i64) -> NaiveTime {
    let mins = i64::from(t.hour()) * 60 + i64::from(t.minute());
    let wrapped = (mins + delta.rem_euclid(24 * 60)).rem_euclid(24 * 60) as u32;
    NaiveTime::from_hms_opt(wrapped / 60, wrapped % 60, 0).expect("valid minute of day")
}

/// Add `n` of `unit` to `date`, rolling overflowing month days forward as Emacs `encode-time` does.
fn add_date(date: NaiveDate, n: i64, unit: Unit) -> Option<NaiveDate> {
    let out = match unit {
        Unit::Day => date.checked_add_signed(TimeDelta::try_days(n)?)?,
        Unit::Week => date.checked_add_signed(TimeDelta::try_days(n.checked_mul(7)?)?)?,
        Unit::Month => {
            let total = i64::from(date.year())
                .checked_mul(12)?
                .checked_add(i64::from(date.month0()))?
                .checked_add(n)?;
            let year = i32::try_from(total.div_euclid(12)).ok()?;
            let month = (total.rem_euclid(12) + 1) as u32;
            let base = NaiveDate::from_ymd_opt(year, month, 1)?;
            base.checked_add_signed(TimeDelta::days(i64::from(date.day0())))?
        }
        Unit::Year => {
            let year = i32::try_from(i64::from(date.year()).checked_add(n)?).ok()?;
            let base = NaiveDate::from_ymd_opt(year, date.month(), 1)?;
            base.checked_add_signed(TimeDelta::days(i64::from(date.day0())))?
        }
        Unit::Hour => return None,
    };
    (0..=9999).contains(&out.year()).then_some(out)
}

impl Moment {
    /// Shift this moment by `n` of `unit`, matching Org's `org-timestamp-change`.
    pub fn add(self, n: i64, unit: Unit) -> Option<Self> {
        if unit == Unit::Hour {
            let time = self.time?;
            let dt = self
                .date
                .and_time(time)
                .checked_add_signed(TimeDelta::try_hours(n)?)?;
            if !(0..=9999).contains(&dt.date().year()) {
                return None;
            }
            let shift = n.rem_euclid(24) * 60;
            return Some(Self {
                date: dt.date(),
                time: Some(dt.time()),
                until: self.until.map(|u| shift_minutes(u, shift)),
            });
        }
        Some(Self {
            date: add_date(self.date, n, unit)?,
            time: self.time,
            until: self.until,
        })
    }

    /// Advance this moment by `repeater` at `now`, as Org's `org-auto-repeat-maybe` does.
    pub fn repeat(self, repeater: Repeater, now: Moment) -> Option<Self> {
        if repeater.value == 0 {
            return None;
        }
        let n = i64::from(repeater.value);
        match repeater.kind {
            RepeatKind::Cumulate => self.add(n, repeater.unit),
            RepeatKind::Restart => self.repeat_restart(n, repeater.unit, now),
            RepeatKind::CatchUp => self.repeat_catch_up(n, repeater.unit, now),
        }
    }

    fn repeat_restart(self, n: i64, unit: Unit, now: Moment) -> Option<Self> {
        if unit == Unit::Hour {
            let time = self.time?;
            let now_time = now.time.unwrap_or(NaiveTime::MIN);
            let delta = (now.date.and_time(now_time) - self.date.and_time(time)).num_minutes();
            let shifted = Self {
                date: now.date,
                time: Some(now_time),
                until: self.until.map(|u| shift_minutes(u, delta)),
            };
            return shifted.add(n, Unit::Hour);
        }
        Self {
            date: now.date,
            time: self.time,
            until: self.until,
        }
        .add(n, unit)
    }

    fn repeat_catch_up(self, n: i64, unit: Unit, now: Moment) -> Option<Self> {
        match unit {
            Unit::Day | Unit::Week => {
                let step = if unit == Unit::Week {
                    n.checked_mul(7)?
                } else {
                    n
                };
                let steps = if self.date <= now.date {
                    (now.date - self.date).num_days() / step + 1
                } else {
                    1
                };
                self.add(steps.checked_mul(step)?, Unit::Day)
            }
            Unit::Hour => {
                let time = self.time?;
                let cur_dt = self.date.and_time(time);
                let now_dt = now.date.and_time(now.time.unwrap_or(NaiveTime::MIN));
                let step_secs = n.checked_mul(3600)?;
                let steps = if cur_dt <= now_dt {
                    (now_dt - cur_dt).num_seconds() / step_secs + 1
                } else {
                    1
                };
                self.add(steps.checked_mul(n)?, Unit::Hour)
            }
            Unit::Month | Unit::Year => {
                let mut cur = self.add(n, unit)?;
                while cur.date <= now.date {
                    if cur.date.day() <= 28 {
                        let behind = if unit == Unit::Month {
                            (i64::from(now.date.year()) - i64::from(cur.date.year())) * 12
                                + i64::from(now.date.month())
                                - i64::from(cur.date.month())
                        } else {
                            i64::from(now.date.year()) - i64::from(cur.date.year())
                        };
                        let skip = (behind / n).saturating_sub(1);
                        if skip > 0 {
                            cur = cur.add(skip.checked_mul(n)?, unit)?;
                        }
                    }
                    cur = cur.add(n, unit)?;
                }
                Some(cur)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(y: i32, mo: u32, d: u32, hm: Option<(u32, u32)>, until: Option<(u32, u32)>) -> Moment {
        Moment {
            date: NaiveDate::from_ymd_opt(y, mo, d).unwrap(),
            time: hm.map(|(h, mi)| NaiveTime::from_hms_opt(h, mi, 0).unwrap()),
            until: until.map(|(h, mi)| NaiveTime::from_hms_opt(h, mi, 0).unwrap()),
        }
    }

    fn rep(kind: RepeatKind, value: u32, unit: Unit) -> Repeater {
        Repeater {
            kind,
            value,
            unit,
            deadline: None,
        }
    }

    #[test]
    fn cumulate_steps_every_unit_and_rolls_overflowing_days() {
        let now = m(2026, 11, 27, Some((10, 5)), None);
        assert_eq!(
            m(2026, 11, 27, None, None).repeat(rep(RepeatKind::Cumulate, 1, Unit::Day), now),
            Some(m(2026, 11, 28, None, None))
        );
        assert_eq!(
            m(2026, 11, 27, None, None).repeat(rep(RepeatKind::Cumulate, 2, Unit::Week), now),
            Some(m(2026, 12, 11, None, None))
        );
        assert_eq!(
            m(2027, 1, 31, None, None).repeat(rep(RepeatKind::Cumulate, 1, Unit::Month), now),
            Some(m(2027, 3, 3, None, None))
        );
        assert_eq!(
            m(2024, 2, 29, None, None).repeat(rep(RepeatKind::Cumulate, 1, Unit::Year), now),
            Some(m(2025, 3, 1, None, None))
        );
        assert_eq!(
            m(2026, 11, 27, Some((23, 0)), Some((23, 30)))
                .repeat(rep(RepeatKind::Cumulate, 2, Unit::Hour), now),
            Some(m(2026, 11, 28, Some((1, 0)), Some((1, 30))))
        );
        assert_eq!(
            m(2026, 11, 27, None, None).repeat(rep(RepeatKind::Cumulate, 2, Unit::Hour), now),
            None
        );
        assert_eq!(
            m(2026, 11, 27, None, None).repeat(rep(RepeatKind::Cumulate, 0, Unit::Day), now),
            None
        );
    }

    #[test]
    fn catch_up_and_restart_advance_past_now() {
        let now = m(2026, 11, 27, Some((10, 5)), None);
        assert_eq!(
            m(2026, 11, 1, None, None).repeat(rep(RepeatKind::CatchUp, 1, Unit::Week), now),
            Some(m(2026, 11, 29, None, None))
        );
        assert_eq!(
            m(2026, 11, 27, None, None).repeat(rep(RepeatKind::CatchUp, 1, Unit::Week), now),
            Some(m(2026, 12, 4, None, None))
        );
        assert_eq!(
            m(2026, 12, 5, None, None).repeat(rep(RepeatKind::CatchUp, 1, Unit::Week), now),
            Some(m(2026, 12, 12, None, None))
        );
        assert_eq!(
            m(2026, 8, 31, None, None).repeat(rep(RepeatKind::CatchUp, 1, Unit::Month), now),
            Some(m(2026, 12, 1, None, None))
        );
        assert_eq!(
            m(1, 1, 31, None, None).repeat(rep(RepeatKind::CatchUp, 1, Unit::Month), now),
            Some(m(2026, 12, 3, None, None))
        );
        assert_eq!(
            m(2026, 11, 1, Some((9, 0)), None).repeat(rep(RepeatKind::Restart, 1, Unit::Week), now),
            Some(m(2026, 12, 4, Some((9, 0)), None))
        );
        assert_eq!(
            m(2026, 11, 27, Some((9, 0)), Some((10, 30)))
                .repeat(rep(RepeatKind::Restart, 2, Unit::Hour), now),
            Some(m(2026, 11, 27, Some((12, 5)), Some((13, 35))))
        );
        assert_eq!(
            m(2026, 11, 27, Some((5, 0)), None)
                .repeat(rep(RepeatKind::CatchUp, 2, Unit::Hour), now),
            Some(m(2026, 11, 27, Some((11, 0)), None))
        );
        assert_eq!(
            m(2026, 11, 27, Some((10, 5)), None)
                .repeat(rep(RepeatKind::CatchUp, 2, Unit::Hour), now),
            Some(m(2026, 11, 27, Some((12, 5)), None))
        );
        assert_eq!(
            m(2026, 11, 27, Some((11, 0)), None)
                .repeat(rep(RepeatKind::CatchUp, 2, Unit::Hour), now),
            Some(m(2026, 11, 27, Some((13, 0)), None))
        );
    }
}
