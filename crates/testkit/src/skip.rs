//! A test that cannot run reports the reason outside the test harness capture.
use std::io::Write;

/// Report that `what` did not run, and why.
pub fn skipped(what: &str, why: &str) {
    writeln!(std::io::stderr().lock(), "SKIPPED: {what}: {why}").expect("write skip report");
}
