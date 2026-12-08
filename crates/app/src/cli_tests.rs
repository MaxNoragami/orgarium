//! Command-line parsing and terminal output.
use crate::cli::{Command, Launch, parse};
use crate::launch::{Started, wait_for};
use std::io;
use std::path::PathBuf;

fn run(args: &[&str]) -> Result<Command, String> {
    parse(args.iter().map(Into::into))
}

fn launch(daemon: bool, foreground: bool, notes: &[&str]) -> Result<Command, String> {
    Ok(Command::Open(Launch {
        daemon,
        foreground,
        notes: notes.iter().map(PathBuf::from).collect(),
    }))
}

fn open(notes: &[&str]) -> Result<Command, String> {
    launch(false, false, notes)
}

fn error(message: &str) -> Result<Command, String> {
    Err(message.into())
}

#[test]
fn the_arguments_parse_to_their_command() {
    let alone = |flag: &str| error(&format!("{flag} takes no other arguments"));
    let cases: Vec<(&[&str], Result<Command, String>)> = vec![
        // Notes open, and none resumes.
        (&[], open(&[])),
        (&["a.org", "b.org"], open(&["a.org", "b.org"])),
        // Foreground and daemon, in any form and order.
        (&["-f"], launch(false, true, &[])),
        (&["--foreground"], launch(false, true, &[])),
        (&["a.org", "-f"], launch(false, true, &["a.org"])),
        (&["-df"], launch(true, true, &[])),
        (&["-fd"], launch(true, true, &[])),
        (&["-d", "-f"], launch(true, true, &[])),
        (&["-f", "-d"], launch(true, true, &[])),
        (&["--daemon", "--foreground"], launch(true, true, &[])),
        (&["-d", "--foreground"], launch(true, true, &[])),
        (&["-d", "a.org"], launch(true, false, &["a.org"])),
        (&["--daemon"], launch(true, false, &[])),
        // Help wins in any form and position.
        (&["-h"], Ok(Command::Help)),
        (&["--help"], Ok(Command::Help)),
        (&["a.org", "-h"], Ok(Command::Help)),
        (&["--licenses", "--help"], Ok(Command::Help)),
        // A double dash ends the flags.
        (&["--", "-h", "--x"], open(&["-h", "--x"])),
        (&["-"], open(&["-"])),
        // Unknown flags.
        (&["-x"], error("unknown option -x")),
        (&["-hx"], error("unknown option -x")),
        (&["--bogus"], error("unknown option --bogus")),
        // Licenses, quit, and version stand alone.
        (&["--licenses"], Ok(Command::Licenses)),
        (&["--licenses", "a.org"], alone("--licenses")),
        (&["--licenses", "-f"], alone("--licenses")),
        (&["--licenses", "--version"], alone("--licenses")),
        (&["--quit"], Ok(Command::Quit)),
        (&["--quit", "a.org"], alone("--quit")),
        (&["--quit", "-d"], alone("--quit")),
        (&["--quit", "--licenses"], alone("--quit")),
        (&["--version"], Ok(Command::Version)),
        (&["--version", "a.org"], alone("--version")),
        (&["--version", "-f"], alone("--version")),
    ];
    for (args, want) in cases {
        assert_eq!(run(args), want, "{args:?}");
    }
}

#[test]
fn parses_file_urls_and_raw_paths_and_ignores_other_schemes() {
    assert_eq!(
        crate::parse_open_url("file:///Users/a/my%20note.org"),
        Some(PathBuf::from("/Users/a/my note.org"))
    );
    assert_eq!(
        crate::parse_open_url("file://localhost/tmp/a.org?x=1#top"),
        Some(PathBuf::from("/tmp/a.org"))
    );
    assert_eq!(
        crate::parse_open_url("/tmp/direct.org"),
        Some(PathBuf::from("/tmp/direct.org"))
    );
    assert_eq!(crate::parse_open_url("https://example.com/a.org"), None);
    assert_eq!(crate::parse_open_url(""), None);
}

#[test]
fn a_started_app_counts_as_running_once_it_answers_or_hands_off() {
    let ms = std::time::Duration::from_millis;
    let mut polls = 0;
    let answers_third = || {
        polls += 1;
        polls == 3
    };
    assert_eq!(wait_for(|| None, answers_third, ms(5000)), Started::Running);
    assert_eq!(
        wait_for(|| Some(true), || false, ms(5000)),
        Started::Running
    );
    assert_eq!(
        wait_for(|| Some(false), || false, ms(5000)),
        Started::Failed
    );
    assert_eq!(wait_for(|| None, || false, ms(120)), Started::TimedOut);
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
fn a_report_names_the_binary_and_survives_a_closed_stderr() {
    let mut out = Vec::new();
    crate::report_to(&mut out, "note.org: not found");
    assert_eq!(out, b"orgarium: note.org: not found\n");
    crate::report_to(Gone, "note.org: not found");
}
