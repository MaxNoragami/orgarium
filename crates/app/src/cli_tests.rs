//! Command-line parsing and terminal output.
use std::io;

/// A stderr whose terminal is gone: every write fails.
struct Gone;

impl io::Write for Gone {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::from(io::ErrorKind::BrokenPipe))
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn report_survives_a_closed_stderr() {
    crate::report_to(Gone, "note.org: not found");
}

#[test]
fn report_prefixes_the_binary_name() {
    let mut out = Vec::new();
    crate::report_to(&mut out, "note.org: not found");
    assert_eq!(out, b"orgarium: note.org: not found\n");
}
