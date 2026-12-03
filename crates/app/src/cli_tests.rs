//! Command-line parsing and terminal output.
use crate::cli::{Command, parse};
use std::io;
use std::path::PathBuf;

fn run(args: &[&str]) -> Result<Command, String> {
    parse(args.iter().map(Into::into))
}

fn open(notes: &[&str]) -> Command {
    Command::Open(notes.iter().map(PathBuf::from).collect())
}

#[test]
fn notes_open_and_none_resumes() {
    assert_eq!(run(&[]), Ok(open(&[])));
    assert_eq!(run(&["a.org", "b.org"]), Ok(open(&["a.org", "b.org"])));
}

#[test]
fn help_wins_in_any_form_and_position() {
    for args in [
        &["-h"][..],
        &["--help"],
        &["a.org", "-h"],
        &["--licenses", "--help"],
    ] {
        assert_eq!(run(args), Ok(Command::Help), "{args:?}");
    }
}

#[test]
fn double_dash_ends_the_flags() {
    assert_eq!(run(&["--", "-h", "--x"]), Ok(open(&["-h", "--x"])));
    assert_eq!(run(&["-"]), Ok(open(&["-"])));
}

#[test]
fn unknown_flags_and_licenses_with_notes_are_errors() {
    assert_eq!(run(&["-x"]), Err("unknown option -x".into()));
    assert_eq!(run(&["-hx"]), Err("unknown option -x".into()));
    assert_eq!(run(&["--bogus"]), Err("unknown option --bogus".into()));
    assert_eq!(
        run(&["--licenses", "a.org"]),
        Err("--licenses takes no notes".into())
    );
}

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
