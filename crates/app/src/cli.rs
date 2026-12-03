//! Command-line options.
use std::ffi::OsString;
use std::path::PathBuf;

pub const USAGE: &str = "usage: orgarium [NOTE.org...] | --licenses | --help";

pub const HELP: &str = "\
usage: orgarium [NOTE.org...]
       orgarium --licenses | --help

Open the notes. With no notes, open the notes that were open when the app last quit.

  --licenses  print the licenses of the code the app is built from
  -h, --help  print this help
";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// Open these notes, or the last session when there are none.
    Open(Vec<PathBuf>),
    Licenses,
    Help,
}

#[derive(Default)]
struct Flags {
    help: bool,
    licenses: bool,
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
    match (flags.licenses, notes.is_empty()) {
        (true, true) => Ok(Command::Licenses),
        (true, false) => Err("--licenses takes no notes".into()),
        (false, _) => Ok(Command::Open(notes)),
    }
}

impl Flags {
    fn long(&mut self, name: &str) -> Result<(), String> {
        match name {
            "help" => self.help = true,
            "licenses" => self.licenses = true,
            _ => return Err(format!("unknown option --{name}")),
        }
        Ok(())
    }

    fn short(&mut self, c: char) -> Result<(), String> {
        match c {
            'h' => self.help = true,
            _ => return Err(format!("unknown option -{c}")),
        }
        Ok(())
    }
}
