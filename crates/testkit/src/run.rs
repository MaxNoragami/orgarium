//! Running a check over inputs, and shrinking a failing input to a short one.
use crate::Input;
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// A property every document must have.
pub trait Check {
    /// Why each of `inputs` fails, or `None` where it passes.
    fn failures(&mut self, inputs: &[&str]) -> Vec<Option<String>>;

    /// How many inputs `failures` takes at once.
    fn batch(&self) -> usize {
        1
    }

    /// Whether a failing document should be shrunk without `FUZZ_SHRINK`.
    fn shrink_by_default(&self) -> bool {
        true
    }
}

/// A check of one document at a time, where a panic is a failure.
pub struct Each<F>(pub F);

impl<F: Fn(&str) -> Result<(), String>> Check for Each<F> {
    fn failures(&mut self, inputs: &[&str]) -> Vec<Option<String>> {
        inputs.iter().map(|s| failure(s, &self.0)).collect()
    }
}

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

/// Why `check` failed on `s`, a panic included, or `None` when it passed.
fn failure(s: &str, check: &impl Fn(&str) -> Result<(), String>) -> Option<String> {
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

/// A short input that still fails, found by cutting pieces from `s`; not always the shortest.
pub fn shrink(s: &str, check: &mut dyn Check) -> String {
    let mut s = s.to_owned();
    let mut cut = s.len().max(1);
    while cut > 0 {
        let mut at = 0;
        while let Some((start, shorter)) = first_failing_cut(&s, at, cut, check) {
            s = shorter;
            at = start;
        }
        cut /= 2;
    }
    s
}

/// The first of `s` with `cut` bytes taken out at `at` or after that still fails, and where.
fn first_failing_cut(
    s: &str,
    mut at: usize,
    cut: usize,
    check: &mut dyn Check,
) -> Option<(usize, String)> {
    while at < s.len() {
        let mut batch = Vec::new();
        while at < s.len() && batch.len() < check.batch().max(1) {
            let mut end = (at + cut).min(s.len());
            while !s.is_char_boundary(end) {
                end += 1;
            }
            batch.push((at, format!("{}{}", &s[..at], &s[end..])));
            at = end;
        }
        let texts: Vec<&str> = batch.iter().map(|(_, t)| t.as_str()).collect();
        if let Some(k) = check.failures(&texts).iter().position(Option::is_some) {
            return Some(batch.swap_remove(k));
        }
    }
    None
}

/// Run `check` on every input and report the first failure, or all under `FUZZ_ALL`.
pub fn run(what: &str, inputs: impl IntoIterator<Item = Input>, check: &mut dyn Check) {
    let all = std::env::var_os("FUZZ_ALL").is_some();
    let shrink_failures = check.shrink_by_default() || std::env::var_os("FUZZ_SHRINK").is_some();
    let mut inputs = inputs.into_iter().peekable();
    let (mut n, mut found) = (0, std::collections::BTreeSet::new());
    while inputs.peek().is_some() {
        let batch: Vec<Input> = inputs.by_ref().take(check.batch().max(1)).collect();
        n += batch.len();
        let texts: Vec<&str> = batch.iter().map(|i| i.text.as_str()).collect();
        let failures = check.failures(&texts);
        assert_eq!(failures.len(), batch.len(), "{what}: one result per input");
        for (input, why) in batch.iter().zip(failures) {
            let Some(why) = why else { continue };
            let (key, report) = report(what, input, &why, check, shrink_failures);
            if !all {
                panic!("{report}");
            }
            if found.insert(key) {
                eprintln!("{report}");
            }
        }
    }
    eprintln!("{what}: {n} inputs, {} distinct failures", found.len());
    assert!(
        found.is_empty(),
        "{what}: {} distinct failures",
        found.len()
    );
}

fn report(
    what: &str,
    input: &Input,
    why: &str,
    check: &mut dyn Check,
    shrink_failure: bool,
) -> (String, String) {
    if input.private {
        let name = &input.name;
        return (
            name.clone(),
            format!("{what}: {name} fails (private input omitted)"),
        );
    }
    let report = format!(
        "{what}: {} fails: {why}\n  input:  {}",
        input.name,
        shown(&input.text)
    );
    if !shrink_failure {
        return (
            input.text.clone(),
            format!("{report}\n  Set FUZZ_SHRINK=1 to reduce this input."),
        );
    }
    let small = shrink(&input.text, check);
    let small_why = check.failures(&[&small]).remove(0).unwrap_or_default();
    let report = format!("{report}\n  shrunk: {small:?}\n  which fails: {small_why}");
    (small, report)
}

/// `s` quoted, or its length when it is long.
fn shown(s: &str) -> String {
    if s.len() > 2000 {
        format!("({} bytes)", s.len())
    } else {
        format!("{s:?}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reporting_without_shrinking_does_not_run_the_check_again() {
        let input = Input::public("case 7 of seed 7", "|-+");
        let mut check = Each(|_: &str| panic!("a report must reuse the failure"));
        let (key, message) = report("table alignment", &input, "column count", &mut check, false);
        assert_eq!(key, input.text);
        assert!(message.contains(&input.name));
        assert!(message.contains("column count"));
        assert!(message.contains("FUZZ_SHRINK=1"));
    }

    #[test]
    fn private_reports_omit_source_and_details_even_if_shrinking_is_requested() {
        let mut input = Input::public("real note 1", "private source text");
        input.private = true;
        let mut check = Each(|_: &str| panic!("private inputs must not be shrunk"));
        let (key, message) = report("table alignment", &input, "private diff", &mut check, true);
        assert_eq!(key, "real note 1");
        assert_eq!(
            message,
            "table alignment: real note 1 fails (private input omitted)"
        );
    }
}
