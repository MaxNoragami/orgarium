//! `make bench`: the time a key takes from input to painted page in each speed case, as a table, held to strict budgets in a frame. Run it in a release build on a quiet machine; "Speed" in `docs/architecture.org` explains the budgets.
mod common;
use common::speed::{
    Case, FRAME, bench, in_code, in_list, in_note, in_openers, in_paragraph, in_shape,
};

/// Runs of each case; the least disturbed counts.
const RUNS: usize = 5;

fn cases() -> Vec<Case> {
    let mut all: Vec<Case> = ["start", "middle", "end"]
        .into_iter()
        .flat_map(|p| [in_note(250, p), in_note(5_000, p)])
        .collect();
    all.extend([in_paragraph(5_000), in_paragraph(20_000)]);
    all.extend([in_openers(5_000), in_openers(20_000)]);
    all.extend([
        in_shape("nested", 10_000),
        in_shape("[x", 20_000),
        in_shape("src_", 20_000),
    ]);
    all.extend([in_list(1_250), in_list(5_000)]);
    all.extend([in_code(500), in_code(2_000)]);
    all
}

#[test]
#[ignore = "a benchmark: run it with make bench"]
fn bench_every_key_fits_in_a_frame() {
    let (mean_budget, key_budget) = (FRAME / 2, FRAME);
    let ms = |d: std::time::Duration| format!("{:.2}", d.as_secs_f64() * 1000.);
    let mut late = Vec::new();
    eprintln!("\n| Case | CPU mean | CPU slowest | Wall median | Wall p90 | Back in the block |");
    eprintln!("|------+----------+-------------+-------------+----------+-------------------|");
    for case in cases() {
        let b = bench(&case, RUNS);
        let t = &b.best;
        eprintln!(
            "| {} | {} | {} | {} | {} | {} |",
            case.name,
            ms(t.per_key()),
            ms(b.slowest),
            ms(t.wall_median()),
            ms(t.wall_p90()),
            b.back.map_or("".into(), ms),
        );
        let back = b.back.unwrap_or_default();
        if t.per_key() > mean_budget || b.slowest > key_budget || back > key_budget {
            late.push(case.name);
        }
    }
    eprintln!(
        "Times in ms a key. The mean is the least disturbed run's; the slowest key is over all runs. \
         Back in the block: the slowest first key after an edit elsewhere left the block's layout alone. \
         Budget: {mean_budget:?} a key on average, {key_budget:?} for the slowest and for back in the block."
    );
    if cfg!(debug_assertions) {
        eprintln!("A debug build: the budgets hold only in a release build.");
        return;
    }
    assert!(late.is_empty(), "over budget: {late:?}");
}
