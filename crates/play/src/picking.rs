//! Setting a heading's date with the date picker, by mouse and keys, the
//! way a person would: open it, page to the month, click the day, type
//! the time on the clock, pick the repeat, Done.
use crate::{Step, Target};
use chrono::{Datelike, NaiveDate};
use org_model::{PlanningItem, PlanningKind, RepeatKind, Unit, When};

fn click(name: impl Into<String>) -> Step {
    Step::Click {
        target: Target::Control {
            name: name.into(),
            dx: 0,
            dy: 0,
        },
        count: 1,
    }
}

/// Steps that set `item` with the picker, when the picker can say it; the
/// rest (ranges, end times, odd repeats, reminders) are typed as Org.
/// The picker opens on `today`'s month.
pub fn by_picker(item: &PlanningItem, today: NaiveDate) -> Option<Vec<Step>> {
    let t = &item.stamp;
    let When::At(m) = &t.when else { return None };
    let key = match item.kind {
        PlanningKind::Deadline => "alt-d",
        PlanningKind::Scheduled => "alt-s",
        PlanningKind::Closed => return None,
    };
    if !t.active || m.until.is_some() || t.warning.is_some() {
        return None;
    }
    let repeat = match t.repeater {
        None => None,
        Some(r) if r.value == 1 && r.deadline.is_none() => {
            let unit = match r.unit {
                Unit::Day => "Day",
                Unit::Week => "Week",
                Unit::Month => "Month",
                Unit::Year => "Year",
                Unit::Hour => return None,
            };
            let kind = match r.kind {
                RepeatKind::Cumulate => None,
                RepeatKind::CatchUp => Some("Future"),
                RepeatKind::Restart => Some("From done"),
            };
            Some((unit, kind))
        }
        Some(_) => return None,
    };
    let mut steps = vec![Step::Keys(key.into())];
    let months = (m.date.year() - today.year()) * 12 + m.date.month() as i32 - today.month() as i32;
    let page = if months >= 0 {
        "calendar-next"
    } else {
        "calendar-prev"
    };
    for _ in 0..months.unsigned_abs() {
        steps.push(click(page));
    }
    steps.push(click(format!("day-{}", m.date)));
    if let Some(time) = m.time {
        steps.push(click("picker-time"));
        let digits: Vec<String> = time
            .format("%H%M")
            .to_string()
            .chars()
            .map(String::from)
            .collect();
        steps.push(Step::Keys(digits.join(" ")));
    }
    if let Some((unit, kind)) = repeat {
        steps.push(click("picker-repeat"));
        steps.push(click(format!("repeat-{unit}")));
        if let Some(kind) = kind {
            steps.push(click(format!("kind-{kind}")));
        }
    }
    steps.push(click("date-done"));
    Some(steps)
}
