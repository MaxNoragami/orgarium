//! Random actions on the picker state, with every rule of the dates
//! requirements checked after every step.
use super::stamp::*;
use super::{Action, Kind, Outcome, PickState, Tab};
use chrono::{NaiveDate, NaiveTime};
use org_model::{PlanningKind, RepeatKind, Timestamp, Unit};
use testkit::Rng;
use ui_kit::calendar::{CalendarEvent as Cal, CalendarView, Nav};
use ui_kit::clock::{ClockEvent as Clk, Mode};

/// Dates the picker opens on, as written, odd spacing included.
const STAMPS: [&str; 20] = [
    "<2026-12-01 Tue>",
    "[2026-12-01 Tue]",
    "<2026-12-01 Tue 10:00>",
    "<2026-12-01 Tue 10:00-11:30>",
    "<2026-12-01 Tue 00:00-00:00>",
    "<2026-12-31 Thu 23:59>",
    "<2026-12-01 Tue>--<2026-12-04 Fri>",
    "<2026-12-01 Tue 10:00>--<2026-12-03 Thu 11:30>",
    "<2026-12-01 Tue 12:00>--<2026-12-03 Thu 09:00>",
    "<2026-12-01 Tue 10:00>--<2026-12-01 Tue 11:30>",
    "<2026-12-04 Fri>--<2026-12-01 Tue>",
    "<2026-12-04 Fri 11:30>--<2026-12-01 Tue 10:00>",
    "<2026-12-01 Tue 11:30-10:00>",
    "<2026-12-01 Tue 12:00>--<2026-12-01 Tue 09:00>",
    "<2026-11-28 Sat .+2d/3d>",
    "<2026-11-28 Sat ++1m --3d>",
    "<2026-12-01 Tue 08:00-09:30 +1w -2d>",
    "<2026-12-01  Tue   10:00 >",
    "<2026-12-01 Tue +1w>--<2026-12-02 Wed>",
    "<%%(diary-float t 4 2)>",
];

const KINDS: [Kind; 4] = [
    Kind::Text,
    Kind::Planning(PlanningKind::Scheduled),
    Kind::Planning(PlanningKind::Deadline),
    Kind::Planning(PlanningKind::Closed),
];

fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 2).unwrap()
}

fn parse(s: &str) -> Timestamp {
    org_syntax::parse_timestamp(s).expect("a timestamp").0
}

/// The start and the end of `t`, each a day and a time.
type Ends = (
    (Option<NaiveDate>, Option<NaiveTime>),
    (Option<NaiveDate>, Option<NaiveTime>),
);

fn ends(t: &Timestamp) -> Ends {
    ((date_of(t), time_of(t)), (end_date(t), end_time(t)))
}

/// A day of the shown weeks, picked at random: disabled days too.
fn shown_day(s: &PickState, r: &mut Rng) -> NaiveDate {
    let weeks = s.calendar.weeks();
    weeks[r.below(weeks.len())][r.below(7)]
}

const NAVS: [Nav; 9] = [
    Nav::Left,
    Nav::Right,
    Nav::Up,
    Nav::Down,
    Nav::PageUp,
    Nav::PageDown,
    Nav::Home,
    Nav::End,
    Nav::Pick,
];

/// One gesture: a click is a press and a release on one day; a drag
/// moves over days between them.
fn gesture(s: &PickState, r: &mut Rng) -> Vec<Action> {
    let c = |e| Action::Calendar(e);
    match r.below(10) {
        0..=2 => {
            let d = shown_day(s, r);
            vec![c(Cal::Press(d)), c(Cal::Release(Some(d)))]
        }
        3 | 4 => {
            let mut out = vec![c(Cal::Press(shown_day(s, r)))];
            for _ in 0..r.below(4) {
                out.push(c(Cal::Drag(shown_day(s, r))));
            }
            let at = (!r.one_in(4)).then(|| shown_day(s, r));
            out.push(c(Cal::Release(at)));
            out
        }
        5 => vec![c(Cal::Hover((!r.one_in(3)).then(|| shown_day(s, r))))],
        6..=8 => vec![c(Cal::Key(NAVS[r.below(9)], r.one_in(3)))],
        _ => vec![c(match r.below(4) {
            0 => Cal::Page(r.one_in(2)),
            1 => Cal::View([CalendarView::Month, CalendarView::Year][r.below(2)]),
            2 => Cal::Month(1 + r.below(12) as u32),
            _ => Cal::Year(2020 + r.below(12) as i32),
        })],
    }
}

fn clock(r: &mut Rng) -> Action {
    let v = r.below(60) as u32;
    Action::Clock(match r.below(7) {
        0 => Clk::Press(v),
        1 => Clk::Drag(v),
        2 => Clk::Release,
        3 => Clk::Digit(r.below(10) as u32),
        4 => Clk::Step([-1, 1, -36, 5][r.below(4)]),
        5 => Clk::Mode([Mode::Hour, Mode::Minute][r.below(2)]),
        _ => Clk::Enter,
    })
}

fn setting(r: &mut Rng) -> Action {
    let every = [
        None,
        Some((1, Unit::Day)),
        Some((1, Unit::Week)),
        Some((3, Unit::Month)),
    ];
    let kinds = [
        RepeatKind::Cumulate,
        RepeatKind::CatchUp,
        RepeatKind::Restart,
    ];
    let tabs = [Tab::Date, Tab::Time, Tab::Repeat];
    match r.below(11) {
        0 | 1 => Action::Tab(tabs[r.below(3)]),
        2 => Action::NextTab(r.one_in(2)),
        3 | 4 => Action::EditEnd(!r.one_in(3)),
        5 => Action::RemoveEnd,
        6 => Action::Planning(
            [
                PlanningKind::Scheduled,
                PlanningKind::Deadline,
                PlanningKind::Closed,
            ][r.below(3)],
        ),
        7 => Action::Active(r.one_in(2)),
        8 => Action::Repeat(every[r.below(4)]),
        9 => Action::RepeatKind(kinds[r.below(3)]),
        _ => Action::Remind(every[r.below(4)]),
    }
}

fn close(r: &mut Rng) -> Action {
    [
        Action::Done,
        Action::Done,
        Action::Escape,
        Action::Outside,
        Action::Remove,
        Action::AllDay,
    ][r.below(6)]
}

/// The next few actions: mostly the calendar and the clock.
fn actions(s: &PickState, r: &mut Rng) -> Vec<Action> {
    match r.below(20) {
        0..=8 => gesture(s, r),
        9..=13 => vec![clock(r)],
        14..=18 => vec![setting(r)],
        _ => vec![close(r)],
    }
}

/// The text the page holds after `out`, for a date written as `written`.
fn text_after(written: &str, out: &Outcome) -> String {
    let date = match out {
        Outcome::Open | Outcome::Close => written.to_owned(),
        Outcome::Write(s) => s
            .as_ref()
            .map(org_syntax::write_timestamp)
            .unwrap_or_default(),
    };
    format!("Meet {date} here\n")
}

/// Check every rule for one step from `was` by `a` to `now`.
fn check(was: &PickState, a: &Action, now: &PickState, out: &Outcome, written: &str) {
    let (t, base) = (&now.stamp, &now.base);
    // An end before its start only as it was opened.
    if ends_early(t) {
        assert_eq!(ends(t), ends(base), "a new end before its start");
    }
    // Each action edits at most one end; a drag sets both, in order.
    let (before, after) = (ends(&was.stamp), ends(t));
    let drag = match (a, was.drag) {
        (Action::Calendar(Cal::Release(at)), Some((x, y))) => {
            let y = at.unwrap_or(y);
            (x != y && was.can_range()).then_some((x.min(y), x.max(y)))
        }
        _ => None,
    };
    match drag {
        Some((x, y)) => assert_eq!((date_of(t), end_date(t)), (Some(x), Some(y)), "a drag"),
        None => assert!(
            before.0 == after.0 || before.1 == after.1,
            "both ends moved: {before:?} to {after:?}"
        ),
    }
    // A click on a disabled day changes nothing; on an enabled one, it
    // moves the edited end to that day and then edits the start.
    if let (Action::Calendar(Cal::Release(Some(d))), Some((x, _))) = (a, was.drag)
        && x == *d
    {
        match was.allows_day(*d) {
            false => assert_eq!(was.stamp, now.stamp, "a disabled day was taken"),
            true => {
                let day = if was.end {
                    end_date(t).or(date_of(t))
                } else {
                    date_of(t)
                };
                assert_eq!(day, Some(*d), "the clicked day");
                assert!(!now.end, "the next click edits the start");
                assert_eq!(Some(now.calendar.cursor()), date_of(t), "the cursor");
            }
        }
    }
    // Enter on a disabled day changes nothing and keeps the picker open.
    if let Action::Calendar(Cal::Key(Nav::Pick, _)) = a
        && was.calendar.view() == CalendarView::Day
        && !was.allows_day(was.calendar.cursor())
    {
        assert_eq!((&was.stamp, out), (&now.stamp, &Outcome::Open), "Enter");
    }
    // What is shown is what would be written, and it reads back the same.
    let org = org_syntax::write_timestamp(t);
    assert_eq!(
        org_syntax::parse_timestamp(&org).map(|p| p.0).as_ref(),
        Some(t),
        "{org}"
    );
    let text = text_after(written, out);
    match out {
        Outcome::Open => {}
        Outcome::Close => assert_eq!(text, format!("Meet {written} here\n")),
        Outcome::Write(Some(s)) => {
            assert!(!now.unchanged(s), "an unchanged date is written");
            let read = org_syntax::parse_timestamp(&text["Meet ".len()..]).map(|p| p.0);
            assert_eq!(read.as_ref(), Some(s), "{text}");
        }
        Outcome::Write(None) => assert!(!now.new, "a new date is removed"),
    }
    // Done on an unchanged date writes nothing; on a new one, writes it.
    if *a == Action::Done {
        let want = match now.unchanged(t) {
            true => Outcome::Close,
            false => Outcome::Write(Some(t.clone())),
        };
        assert_eq!(*out, want, "Done");
    }
}

/// How much a run did: actions, drags that set a range, and Shift steps
/// that moved an end.
#[derive(Default)]
struct Tally {
    steps: usize,
    drags: usize,
    extends: usize,
}

/// Run one random sequence.
fn run(seed: u64, n: &mut Tally) {
    let mut r = Rng::new(seed);
    let new = r.one_in(6);
    let written = match new {
        true => format!("<{} Wed>", today().format("%Y-%m-%d")),
        false => STAMPS[r.below(STAMPS.len())].to_owned(),
    };
    let kind = KINDS[r.below(4)];
    let mut s = PickState::new(parse(&written), kind, new, today());
    let mut steps = Vec::new();
    for _ in 0..60 {
        for a in actions(&s, &mut r) {
            let was = s.clone();
            steps.push(a);
            let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let out = s.apply(&a);
                check(&was, &a, &s, &out, &written);
                out
            }))
            .unwrap_or_else(|e| {
                let why = e
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()));
                panic!("seed {seed}, {written} as {kind:?} (new: {new}), after {steps:#?}: {why:?}")
            });
            n.steps += 1;
            let moved = ends(&was.stamp) != ends(&s.stamp);
            match a {
                Action::Calendar(Cal::Release(_)) if moved && end_date(&s.stamp).is_some() => {
                    n.drags += usize::from(was.drag.is_some_and(|(x, y)| x != y))
                }
                Action::Calendar(Cal::Key(_, true)) if moved => n.extends += 1,
                _ => {}
            }
            if out != Outcome::Open {
                return;
            }
        }
    }
}

#[test]
fn random_actions_keep_every_date_rule() {
    let cases = testkit::cases(3000);
    let mut n = Tally::default();
    for seed in 0..cases as u64 {
        run(seed, &mut n);
    }
    let Tally {
        steps,
        drags,
        extends,
    } = n;
    assert!(steps > cases * 5, "the sequences are long enough: {steps}");
    assert!(
        drags > cases / 20 && extends > cases / 20,
        "{drags} drags, {extends} Shift steps"
    );
}

#[test]
fn every_starting_date_reads_back_as_written_or_as_the_same_date() {
    for s in STAMPS {
        let t = parse(s);
        let org = org_syntax::write_timestamp(&t);
        assert_eq!(parse(&org), t, "{s}");
    }
}
