use std::io::Write;

pub fn skipped(what: &str, why: &str) {
    writeln!(std::io::stderr().lock(), "SKIPPED: {what}: {why}").expect("write skip report");
}
