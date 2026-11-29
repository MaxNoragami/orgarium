//! Random Org input: the parser never panics and always round-trips, `FUZZ_CASES` cases per test.
mod canon;
mod random;

use org_model::BlockKind;
use random::Rng;
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};

thread_local! {
    static QUIET: Cell<bool> = const { Cell::new(false) };
}

/// Keep panics caught by `failure` out of the test output.
fn quiet_panics() {
    static HOOK: std::sync::Once = std::sync::Once::new();
    HOOK.call_once(|| {
        let report = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if !QUIET.get() {
                report(info);
            }
        }));
    });
}

/// Why `check` failed on `s`, or `None` when it passed.
fn failure(s: &str, check: fn(&str) -> Result<(), String>) -> Option<String> {
    quiet_panics();
    QUIET.set(true);
    let result = catch_unwind(AssertUnwindSafe(|| check(s)));
    QUIET.set(false);
    match result {
        Ok(Ok(())) => None,
        Ok(Err(why)) => Some(why),
        Err(payload) => Some(match payload.downcast_ref::<String>() {
            Some(m) => format!("panic: {m}"),
            None => format!("panic: {:?}", payload.downcast_ref::<&str>()),
        }),
    }
}

/// The shortest input found by cutting pieces from `s` that still fails.
fn shrink(s: &str, check: fn(&str) -> Result<(), String>) -> String {
    let mut s = s.to_owned();
    let mut cut = s.len().max(1);
    while cut > 0 {
        let mut at = 0;
        while at < s.len() {
            let mut end = (at + cut).min(s.len());
            while !s.is_char_boundary(end) {
                end += 1;
            }
            let shorter = format!("{}{}", &s[..at], &s[end..]);
            if failure(&shorter, check).is_some() {
                s = shorter;
            } else {
                at = end;
            }
        }
        cut /= 2;
    }
    s
}

/// Run `check` on every input, and fail with the shortest failing one, or all with `FUZZ_ALL`.
fn run(inputs: impl Iterator<Item = String>, check: fn(&str) -> Result<(), String>) {
    let all = std::env::var_os("FUZZ_ALL").is_some();
    let mut found = std::collections::BTreeSet::new();
    let mut n = 0;
    for s in inputs {
        n += 1;
        if failure(&s, check).is_some() {
            let small = shrink(&s, check);
            let why = failure(&small, check).unwrap_or_default();
            if !all {
                panic!("case {n} fails: {why}\n  input:  {s:?}\n  shrunk: {small:?}");
            }
            if found.insert(small.clone()) {
                eprintln!("case {n}: {small:?}\n  {why}");
            }
        }
    }
    eprintln!("{n} cases, {} distinct failures", found.len());
    assert!(found.is_empty());
}

fn round_trips(s: &str) -> Result<(), String> {
    let doc = org_syntax::parse(s);
    let written = org_syntax::write(&doc);
    if written != s {
        return Err(format!("written back as {written:?}"));
    }
    let canonical = canon::canonical(&doc);
    let rewritten = org_syntax::write(&canonical);
    let again = canon::canonical(&org_syntax::parse(&rewritten));
    let exempt = canon::difference(&canonical, &again)
        .map_err(|why| format!("canonical form {rewritten:?} reads differently: {why}"))?;
    let (before, after) = (
        canon::written_blocks(&canonical),
        canon::written_blocks(&again),
    );
    let moved = (0..before.len()).find(|&n| !exempt.contains(&n) && before[n] != after[n]);
    if let Some(n) = moved {
        return Err(format!(
            "canonical form {rewritten:?} is not stable at block {n}"
        ));
    }
    Ok(())
}

/// Inline text with every atom written from its structure, entities too, reads the same.
fn inline_rewrites(s: &str) -> Result<(), String> {
    let bare = |s: &str| {
        let mut r = org_syntax::parse_inline(s);
        r.atoms.iter_mut().for_each(|a| a.source = None);
        r
    };
    let rich = bare(s);
    let written = org_syntax::write_inline(&rich);
    if bare(&written) != rich {
        return Err(format!("written as {written:?}, which reads differently"));
    }
    Ok(())
}

/// Inline scanners on text, and spans that sit inside it, in order.
fn inline_holds(s: &str) -> Result<(), String> {
    org_syntax::parse_inline(s);
    let mut end = 0;
    for span in org_syntax::spans::spans(s) {
        let r = &span.range;
        if r.start < end || r.end > s.len() || r.start >= r.end || s.get(r.clone()).is_none() {
            return Err(format!("span {r:?} after {end}"));
        }
        end = r.end;
    }
    for (at, _) in s.char_indices() {
        if let Some((_, len)) = org_syntax::parse_timestamp(&s[at..])
            && s.get(at..at + len).is_none()
        {
            return Err(format!("timestamp at {at} of length {len}"));
        }
    }
    Ok(())
}

#[test]
fn random_documents_round_trip() {
    let mut rng = Rng::new(1);
    let n = random::cases(3000);
    run((0..n).map(|_| random::document(&mut rng, 30)), round_trips);
}

#[test]
fn mutated_fixtures_round_trip() {
    let seeds = random::seeds();
    assert!(seeds.len() > 100, "found {} seeds", seeds.len());
    assert!(
        seeds[0].starts_with("#+title: Contributing"),
        "seeds come in path order"
    );
    let mut rng = Rng::new(2);
    let n = random::cases(3000);
    let inputs = (0..n).map(|_| {
        let mut joined = String::new();
        for _ in 0..1 + rng.below(4) {
            joined.push_str(&seeds[rng.below(seeds.len())]);
            joined.push_str(&random::insertion(&mut rng, &seeds));
        }
        random::mutate(&mut rng, &joined, &seeds)
    });
    run(inputs, round_trips);
}

#[test]
fn random_inline_text_scans() {
    let mut rng = Rng::new(3);
    let n = random::cases(3000);
    let inputs = (0..n).map(|_| match rng.below(3) {
        0 => random::line(&mut rng),
        1 => random::document(&mut rng, 3),
        _ => random::inline(&mut rng),
    });
    run(inputs, inline_holds);
}

#[test]
fn random_inline_text_with_edited_atoms_rewrites() {
    let mut rng = Rng::new(5);
    let n = random::cases(3000);
    let inputs = (0..n).map(|_| match rng.below(2) {
        0 => random::line(&mut rng),
        _ => random::inline(&mut rng),
    });
    run(inputs, inline_rewrites);
}

#[test]
fn shrinking_finds_the_failing_part() {
    let check: fn(&str) -> Result<(), String> = |s| {
        assert!(!s.contains("字!"), "boom");
        Ok(())
    };
    assert_eq!(shrink("* a 字! b\n", check), "字!");
    assert!(failure("字!", check).unwrap().contains("boom"));
}

#[test]
fn only_the_heading_a_keyword_captures_may_change() {
    for s in [
        "#+TODO: <2026-11-30\n* <2026-11-30> x\n",
        "#+TODO: [#A]\n* [#A]x :t:\n",
    ] {
        assert_eq!(round_trips(s), Ok(()), "{s:?}");
    }
    let doc = canon::canonical(&org_syntax::parse(
        "#+TODO: <2026-11-30\n* <2026-11-30> x\n",
    ));
    let mut again = canon::canonical(&org_syntax::parse(&org_syntax::write(&doc)));
    if let BlockKind::Heading(h) = &mut again.blocks[1].kind {
        h.tags = vec!["extra".into()];
    }
    assert!(
        canon::difference(&doc, &again).is_err(),
        "a change beyond the keyword is caught"
    );
}
