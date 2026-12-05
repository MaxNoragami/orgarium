//! Command-line options.
use std::ffi::OsString;
use std::path::PathBuf;

pub const USAGE: &str =
    "usage: orgarium [-df] [NOTE.org...] | --quit | --licenses | --version | --help";

pub const HELP: &str = "\
usage: orgarium [-df] [NOTE.org...]
       orgarium --quit | --licenses | --version | --help

Open the notes in the running app. If it is not running, start it in the background.
With no notes, open the notes that were open when the app last quit, unless -d is given.
In the background, the app writes its log to $XDG_STATE_HOME/orgarium/log.

  -d, --daemon      keep the app running with no windows open
  -f, --foreground  run the app in this terminal and print its log here
      --quit        ask the running app to quit, as Ctrl-Q does
      --licenses    print the licenses of the code the app is built from
      --version     print the version
  -h, --help        print this help
";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Open(Launch),
    Quit,
    Licenses,
    Version,
    Help,
}

/// Open these notes, or the last session when there are none.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Launch {
    pub daemon: bool,
    pub foreground: bool,
    pub notes: Vec<PathBuf>,
}

#[derive(Default)]
struct Flags {
    help: bool,
    quit: bool,
    licenses: bool,
    version: bool,
    daemon: bool,
    foreground: bool,
}

/// Read the arguments after the binary name. Short flags combine, and `--` ends the flags.
pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Command, String> {
    let (mut flags, mut notes) = (Flags::default(), Vec::new());
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--") => notes.extend(args.by_ref().map(PathBuf::from)),
            Some(long) if long.starts_with("--") => flags.long(&long[2..])?,
            Some(short) if short.len() > 1 && short.starts_with('-') => {
                short[1..].chars().try_for_each(|c| flags.short(c))?
            }
            _ => notes.push(PathBuf::from(arg)),
        }
    }
    if flags.help {
        return Ok(Command::Help);
    }
    let launch = Launch {
        daemon: flags.daemon,
        foreground: flags.foreground,
        notes,
    };
    let alone = launch == Launch::default();
    let mut lone = [
        (flags.quit, "--quit", Command::Quit),
        (flags.licenses, "--licenses", Command::Licenses),
        (flags.version, "--version", Command::Version),
    ]
    .into_iter()
    .filter_map(|(on, name, command)| on.then_some((name, command)));
    match lone.next() {
        None => Ok(Command::Open(launch)),
        Some((_, command)) if alone && lone.next().is_none() => Ok(command),
        Some((name, _)) => Err(format!("{name} takes no other arguments")),
    }
}

impl Flags {
    fn long(&mut self, name: &str) -> Result<(), String> {
        match name {
            "help" => self.help = true,
            "quit" => self.quit = true,
            "licenses" => self.licenses = true,
            "version" => self.version = true,
            "daemon" => self.daemon = true,
            "foreground" => self.foreground = true,
            _ => return Err(format!("unknown option --{name}")),
        }
        Ok(())
    }

    fn short(&mut self, c: char) -> Result<(), String> {
        match c {
            'h' => self.help = true,
            'd' => self.daemon = true,
            'f' => self.foreground = true,
            _ => return Err(format!("unknown option -{c}")),
        }
        Ok(())
    }
}
