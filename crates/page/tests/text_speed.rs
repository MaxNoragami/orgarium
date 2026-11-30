//! Typing cost grows with the edit, not with the note: long against short of the same shape, and a generous ceiling (acceptance scenario 14). "Speed" in `docs/architecture.org` gives the reasons for each bound; `make bench` holds the strict budgets.
mod common;
use common::speed::{Case, FRAME, Typed, in_code, in_list, in_note, in_paragraph, in_turns};
use std::sync::Mutex;
use std::time::Duration;

/// Runs of each case; the least disturbed counts.
const RUNS: usize = 3;

/// One speed test at a time, so they do not share the machine with each other.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn report(case: &Case, t: &Typed) {
    eprintln!(
        "typing in a {}: {:?} a key on the CPU, slowest {:?}; wall clock median {:?}, 90th percentile {:?}",
        case.name,
        t.per_key(),
        t.slowest(),
        t.wall_median(),
        t.wall_p90(),
    );
}

/// Type into `short` and `long` in turns; `long` may cost at most `ratio` times `short` a key, and at most `ceiling`.
fn holds(short: &Case, long: &Case, ratio: u32, ceiling: Duration) {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (s, l) = in_turns(short, long, RUNS);
    report(short, &s);
    report(long, &l);
    let (s, l) = (s.per_key(), l.per_key());
    assert!(
        l <= s * ratio,
        "typing in a {} costs {l:?} a key against {s:?} in a {}, over {ratio} times",
        long.name,
        short.name,
    );
    assert!(
        l <= ceiling,
        "typing in a {} costs {l:?} a key, over {ceiling:?}",
        long.name
    );
}

#[test]
fn typing_in_a_long_note_costs_about_what_it_costs_in_a_short_one() {
    for place in ["start", "middle", "end"] {
        holds(&in_note(250, place), &in_note(5_000, place), 2, FRAME);
    }
}

#[test]
fn typing_in_a_very_long_paragraph_grows_with_its_length_not_faster() {
    holds(&in_paragraph(5_000), &in_paragraph(20_000), 6, FRAME * 10);
}

#[test]
fn typing_in_a_long_nested_list_costs_less_than_its_length_grows() {
    holds(&in_list(1_250), &in_list(5_000), 3, FRAME);
}

#[test]
fn typing_in_a_long_indented_code_block_grows_with_its_length_not_faster() {
    holds(&in_code(500), &in_code(2_000), 6, FRAME * 4);
}
