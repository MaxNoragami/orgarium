//! Random actions on the picker state, from the controls each state shows
//! and some it hides, each checked against `oracle.rs`.
use super::oracle::{end, ends_row, expect, start};
use super::oracle_days::{Press, follow, holds};
use super::{Action, Kind, Outcome, PickState, Tab};
use chrono::NaiveDate;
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

const PLANS: [PlanningKind; 3] = [
    PlanningKind::Scheduled,
    PlanningKind::Deadline,
    PlanningKind::Closed,
];

const EVERY: [Option<(u32, Unit)>; 4] = [
    None,
    Some((1, Unit::Day)),
    Some((1, Unit::Week)),
    Some((3, Unit::Month)),
];

/// A press on an end of the range, a drag over days, now and then
/// turning the month, and a release, mostly on a day.
fn grab(s: &PickState, r: &mut Rng, ends: (NaiveDate, NaiveDate)) -> Vec<Action> {
    let c = |e| Action::Calendar(e);
    let mut out = vec![c(Cal::Press(if r.one_in(2) { ends.0 } else { ends.1 }))];
    let drags = if r.one_in(5) { 0 } else { 1 + r.below(3) };
    for _ in 0..drags {
        if r.one_in(6) {
            out.push(interrupt(r));
        }
        out.push(c(Cal::Drag(shown_day(s, r))));
    }
    out.push(c(Cal::Release((!r.one_in(5)).then(|| shown_day(s, r)))));
    out
}

/// Something that comes while a press is held: mostly Page Up or Page
/// Down, else a key that picks or moves an end, Escape, a cancel, a move
/// with the button up, or a switch of tab.
fn interrupt(r: &mut Rng) -> Action {
    let c = |e| Action::Calendar(e);
    match r.below(12) {
        0..=5 => c(Cal::Key([Nav::PageUp, Nav::PageDown][r.below(2)], false)),
        6 => c(Cal::Key(NAVS[r.below(9)], true)),
        7 => c(Cal::Key(Nav::Pick, false)),
        8 => Action::Escape,
        9 => c(Cal::Cancel),
        10 => c(Cal::Hover(None)),
        _ => Action::NextTab(r.one_in(2)),
    }
}

/// A calendar gesture: a click is a press and a release on one day; a
/// drag moves over days between them.
fn gesture(s: &PickState, r: &mut Rng) -> Vec<Action> {
    let c = |e| Action::Calendar(e);
    let (first, last) = (start(&s.stamp), end(&s.stamp));
    if let (Kind::Text, Some(a), (b, Some(_)) | (b @ Some(_), _)) = (s.kind, first.0, last)
        && r.one_in(3)
    {
        return grab(s, r, (a, b.unwrap_or(a)));
    }
    match r.below(11) {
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
        6 => vec![c(Cal::Activate(shown_day(s, r)))],
        7 | 8 => vec![c(Cal::Key(NAVS[r.below(9)], r.one_in(2)))],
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

/// An action from a control the card shows in state `s`.
fn shown(s: &PickState, r: &mut Rng) -> Vec<Action> {
    let mut out: Vec<Action> = vec![
        Action::Tab([Tab::Date, Tab::Time, Tab::Repeat][r.below(3)]),
        Action::NextTab(r.one_in(2)),
    ];
    match s.kind {
        Kind::Planning(_) => out.extend(
            PLANS
                .iter()
                .filter(|k| !s.taken.contains(k))
                .map(|k| Action::Planning(*k)),
        ),
        Kind::Text => out.push(Action::Active(r.one_in(2))),
    }
    if ends_row(s) {
        out.extend([Action::EditEnd(!r.one_in(3)), Action::RemoveEnd]);
    }
    // The tab's own control half the time, else any control on the card.
    match s.tab {
        Tab::Date if r.one_in(2) => return gesture(s, r),
        Tab::Time if r.one_in(2) => return vec![clock(r)],
        Tab::Date => {}
        Tab::Time => out.push(Action::AllDay),
        Tab::Repeat => {
            out.extend([
                Action::Repeat(EVERY[r.below(4)]),
                Action::Remind(EVERY[r.below(4)]),
            ]);
            if s.stamp.repeater.is_some() {
                out.push(Action::RepeatKind(
                    [
                        RepeatKind::Cumulate,
                        RepeatKind::CatchUp,
                        RepeatKind::Restart,
                    ][r.below(3)],
                ));
            }
        }
    }
    vec![out[r.below(out.len())]]
}

/// An action from a control the card hides or disables in state `s`.
fn hidden(s: &PickState, r: &mut Rng) -> Option<Action> {
    let mut out = Vec::new();
    if s.tab != Tab::Date {
        out.extend(gesture(s, r).into_iter().filter(|a| {
            matches!(
                a,
                Action::Calendar(Cal::Release(_) | Cal::Activate(_) | Cal::Key(..))
            )
        }));
    }
    if s.tab != Tab::Time {
        out.extend([clock(r), Action::AllDay]);
    }
    if s.tab != Tab::Repeat {
        out.extend([
            Action::Repeat(EVERY[1 + r.below(3)]),
            Action::Remind(EVERY[1 + r.below(3)]),
        ]);
    }
    if !ends_row(s) {
        out.extend([Action::EditEnd(true), Action::RemoveEnd]);
    }
    match s.kind {
        Kind::Planning(_) => {
            out.extend(s.taken.iter().map(|k| Action::Planning(*k)));
            out.push(Action::Active(r.one_in(2)));
        }
        Kind::Text => out.push(Action::Planning(PLANS[r.below(3)])),
    }
    (!out.is_empty()).then(|| out[r.below(out.len())])
}

/// The next few actions: mostly shown controls, sometimes a hidden one,
/// now and then a close.
fn actions(s: &PickState, r: &mut Rng) -> Vec<Action> {
    match r.below(24) {
        0..=17 => shown(s, r),
        18..=20 => hidden(s, r).into_iter().collect(),
        _ => vec![
            [
                Action::Done,
                Action::Done,
                Action::Escape,
                Action::Outside,
                Action::Remove,
            ][r.below(5)],
        ],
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

/// Check one step: what the action should do, the rules that always hold,
/// and the text the page would hold.
/// `press` is the press the reference follows, before `a`; returns the
/// one after it.
fn check(
    (was, a, now, out): (&PickState, &Action, &PickState, &Outcome),
    written: &str,
    press: Option<Press>,
) -> Option<Press> {
    expect(was, a, now, out, press);
    super::oracle::always(was, a, now, press);
    let after = follow(press, was, a);
    holds(now, after);
    let text = text_after(written, out);
    match out {
        Outcome::Close => assert_eq!(text, format!("Meet {written} here\n"), "byte for byte"),
        Outcome::Write(Some(s)) => {
            let read = org_syntax::parse_timestamp(&text["Meet ".len()..]).map(|p| p.0);
            assert_eq!(read.as_ref(), Some(s), "{text}");
        }
        _ => {}
    }
    after
}

/// How much a run did: actions, hidden controls tried, drags that set a
/// range, held ends dropped and those that swapped, Shift steps that moved
/// an end, and shown controls by family.
#[derive(Default)]
struct Tally {
    steps: usize,
    hidden: usize,
    drags: usize,
    grabs: usize,
    swaps: usize,
    extends: usize,
    families: std::collections::BTreeMap<&'static str, usize>,
}

/// The family of a shown control `a` in state `s`, for coverage.
fn family(s: &PickState, a: &Action) -> Option<&'static str> {
    Some(match a {
        Action::Calendar(Cal::Release(_) | Cal::Activate(_)) if s.tab == Tab::Date => "day",
        Action::Calendar(Cal::Key(..)) if s.tab == Tab::Date => "calendar key",
        Action::Clock(_) if s.tab == Tab::Time => "clock",
        Action::AllDay if s.tab == Tab::Time => "all day",
        Action::Repeat(_) if s.tab == Tab::Repeat => "repeat",
        Action::RepeatKind(_) if s.tab == Tab::Repeat => "repeat kind",
        Action::Remind(_) if s.tab == Tab::Repeat => "remind",
        Action::Planning(_) | Action::Active(_) => "type",
        Action::EditEnd(_) if ends_row(s) => "edit end",
        Action::RemoveEnd if ends_row(s) => "remove end",
        Action::Tab(_) | Action::NextTab(_) => "tab",
        Action::Done | Action::Escape | Action::Outside | Action::Remove => "close",
        _ => return None,
    })
}

const FAMILIES: [&str; 12] = [
    "day",
    "calendar key",
    "clock",
    "all day",
    "repeat",
    "repeat kind",
    "remind",
    "type",
    "edit end",
    "remove end",
    "tab",
    "close",
];

/// Run one random sequence.
fn run(seed: u64, n: &mut Tally) {
    let mut r = Rng::new(seed);
    let new = r.one_in(6);
    let written = match new {
        true => format!("<{} Wed>", today().format("%Y-%m-%d")),
        false => STAMPS[r.below(STAMPS.len())].to_owned(),
    };
    let kind = KINDS[r.below(4)];
    let taken = match kind {
        Kind::Planning(k) => PLANS
            .iter()
            .copied()
            .filter(|p| *p != k && r.one_in(2))
            .collect(),
        Kind::Text => Vec::new(),
    };
    let mut s = PickState::new(parse(&written), kind, new, today()).taking(taken);
    let mut steps = Vec::new();
    let mut press = None;
    for _ in 0..60 {
        for a in actions(&s, &mut r) {
            let was = s.clone();
            steps.push(a);
            let (out, held) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let out = s.apply(&a);
                (out.clone(), check((&was, &a, &s, &out), &written, press))
            }))
            .map(|(out, after)| {
                let held = press.filter(|p| p.moved).and_then(|p| p.held);
                press = after;
                (out, held)
            })
            .unwrap_or_else(|e| {
                let why = e
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()));
                panic!("seed {seed}, {written} as {kind:?} (new: {new}), after {steps:#?}: {why:?}")
            });
            n.steps += 1;
            if let Some(f) = family(&was, &a) {
                *n.families.entry(f).or_default() += 1;
            }
            let ends = |t| (start(t), end(t));
            let moved = ends(&was.stamp) != ends(&s.stamp);
            match a {
                Action::Calendar(Cal::Release(_)) if moved && held.is_some() => {
                    n.grabs += 1;
                    n.swaps += usize::from(
                        start(&s.stamp).0 != start(&was.stamp).0
                            && end(&s.stamp).0 != end(&was.stamp).0,
                    );
                }
                Action::Calendar(Cal::Release(_)) if moved && end(&s.stamp).0.is_some() => {
                    n.drags += 1
                }
                Action::Calendar(Cal::Key(_, true)) if moved => n.extends += 1,
                _ if was.stamp == s.stamp && hidden_now(&was, &a) => n.hidden += 1,
                _ => {}
            }
            if out != Outcome::Open {
                return;
            }
        }
    }
}

/// Was `a` from a control the card hid in `s`?
fn hidden_now(s: &PickState, a: &Action) -> bool {
    match a {
        Action::Calendar(_) => s.tab != Tab::Date,
        Action::Clock(_) | Action::AllDay => s.tab != Tab::Time,
        Action::EditEnd(_) | Action::RemoveEnd => !ends_row(s),
        _ => false,
    }
}

#[test]
fn random_actions_do_what_each_control_says() {
    let cases = testkit::cases(3000, 30_000);
    let mut n = Tally::default();
    for seed in 0..cases as u64 {
        run(seed, &mut n);
    }
    for f in FAMILIES {
        let got = n.families.get(f).copied().unwrap_or(0);
        assert!(
            got >= cases / 50,
            "{f}: only {got} actions in {cases} sequences"
        );
    }
    let Tally {
        steps,
        hidden,
        drags,
        grabs,
        swaps,
        extends,
        ..
    } = n;
    assert!(steps > cases * 5, "the sequences are long enough: {steps}");
    assert!(
        hidden > cases / 10 && drags > cases / 100 && extends > cases / 100,
        "{hidden} hidden controls, {drags} drags, {extends} Shift steps"
    );
    assert!(
        grabs > cases / 40 && swaps > cases / 200,
        "{grabs} held ends dropped, {swaps} of them past the other end"
    );
}

#[test]
fn a_day_activated_without_the_pointer_is_a_click() {
    let mut s = PickState::new(parse("<2026-12-01 Tue>"), Kind::Text, false, today());
    let day = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
    assert_eq!(
        s.apply(&Action::Calendar(Cal::Activate(day))),
        Outcome::Open
    );
    assert_eq!(org_syntax::write_timestamp(&s.stamp), "<2026-12-03 Thu>");
}

#[test]
fn every_starting_date_reads_back_as_written_or_as_the_same_date() {
    for s in STAMPS {
        let t = parse(s);
        let org = org_syntax::write_timestamp(&t);
        assert_eq!(parse(&org), t, "{s}");
    }
}
