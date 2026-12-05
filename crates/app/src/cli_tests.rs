//! Command-line parsing and terminal output.
use crate::cli::{Command, Launch, parse};
use crate::launch::{Started, wait_for};
use std::io;
use std::path::PathBuf;

fn run(args: &[&str]) -> Result<Command, String> {
    parse(args.iter().map(Into::into))
}

fn open(notes: &[&str]) -> Command {
    launch(false, false, notes)
}

fn launch(daemon: bool, foreground: bool, notes: &[&str]) -> Command {
    Command::Open(Launch {
        daemon,
        foreground,
        notes: notes.iter().map(PathBuf::from).collect(),
    })
}

#[test]
fn foreground_in_any_form() {
    for args in [&["-f"][..], &["--foreground"], &["a.org", "-f"]] {
        let notes: Vec<_> = args
            .iter()
            .copied()
            .filter(|a| !a.starts_with('-'))
            .collect();
        assert_eq!(run(args), Ok(launch(false, true, &notes)), "{args:?}");
    }
}

#[test]
fn daemon_and_foreground_combine_in_any_order_and_form() {
    let both = [
        &["-df"][..],
        &["-fd"],
        &["-d", "-f"],
        &["-f", "-d"],
        &["--daemon", "--foreground"],
        &["-d", "--foreground"],
    ];
    for args in both {
        assert_eq!(run(args), Ok(launch(true, true, &[])), "{args:?}");
    }
    assert_eq!(run(&["-d", "a.org"]), Ok(launch(true, false, &["a.org"])));
    assert_eq!(run(&["--daemon"]), Ok(launch(true, false, &[])));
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
fn unknown_flags_and_licenses_with_other_arguments_are_errors() {
    assert_eq!(run(&["-x"]), Err("unknown option -x".into()));
    assert_eq!(run(&["-hx"]), Err("unknown option -x".into()));
    assert_eq!(run(&["--bogus"]), Err("unknown option --bogus".into()));
    for args in [&["--licenses", "a.org"][..], &["--licenses", "-f"]] {
        let want = Err("--licenses takes no other arguments".into());
        assert_eq!(run(args), want, "{args:?}");
    }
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

#[test]
fn quit_stands_alone() {
    assert_eq!(run(&["--quit"]), Ok(Command::Quit));
    for args in [
        &["--quit", "a.org"][..],
        &["--quit", "-d"],
        &["--quit", "--licenses"],
    ] {
        let want = Err("--quit takes no other arguments".into());
        assert_eq!(run(args), want, "{args:?}");
    }
}

#[test]
fn version_stands_alone() {
    assert_eq!(run(&["--version"]), Ok(Command::Version));
    for args in [&["--version", "a.org"][..], &["--version", "-f"]] {
        let want = Err("--version takes no other arguments".into());
        assert_eq!(run(args), want, "{args:?}");
    }
    let want = Err("--licenses takes no other arguments".into());
    assert_eq!(run(&["--licenses", "--version"]), want);
}
