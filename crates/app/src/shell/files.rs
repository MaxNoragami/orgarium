//! What a notebook's page does to its files: checking a name, renaming, starting a note, and the OS's trash.
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

/// Names Windows keeps for devices, whatever follows the dot.
const RESERVED: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// `name` if every OS the app runs on takes it as a file's name, else why not.
pub(super) fn checked(name: &str) -> Result<&str, String> {
    let name = name.trim();
    let stem = name.split('.').next().unwrap_or("").to_ascii_lowercase();
    if name.is_empty() || name == "." || name == ".." {
        Err("A name cannot be empty.".into())
    } else if let Some(c) = name
        .chars()
        .find(|c| r#"/\:*?"<>|"#.contains(*c) || c.is_control())
    {
        Err(format!("A name cannot hold {c:?}."))
    } else if name.ends_with('.') {
        Err("A name cannot end with a dot.".into())
    } else if RESERVED.contains(&stem.as_str()) {
        Err(format!("Windows keeps the name {name:?} for itself."))
    } else {
        Ok(name)
    }
}

/// Where `path` goes when named `name` in its folder: a note keeps the `.org` it would lose.
pub(super) fn renamed(path: &Path, name: &str, note: bool) -> Result<PathBuf, String> {
    let name = checked(name)?;
    let org = name.to_ascii_lowercase().ends_with(".org");
    let name = if note && !org {
        format!("{name}.org")
    } else {
        name.to_owned()
    };
    Ok(path.with_file_name(name))
}

/// Move `from` to `to` in the same folder, never over a file that is there.
pub(super) fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let same = from.to_string_lossy().to_lowercase() == to.to_string_lossy().to_lowercase();
    if to.exists() && !same {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} is there already", name(to)),
        ));
    }
    fs::rename(from, to)
}

/// A new, empty note in `dir`: `Untitled.org`, or `Untitled 2.org` and on when that is taken.
pub(super) fn new_note(dir: &Path) -> io::Result<PathBuf> {
    for n in 1.. {
        let name = if n == 1 {
            "Untitled.org".to_owned()
        } else {
            format!("Untitled {n}.org")
        };
        let path = dir.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!("a free name comes before the numbers run out")
}

/// Move `path` to the OS's trash, or into `bin` in its place, as tests do.
pub(super) fn to_trash(path: &Path, bin: Option<&Path>) -> Result<(), String> {
    match bin {
        Some(bin) => fs::rename(path, bin.join(name(path))).map_err(|e| e.to_string()),
        None => trash::delete(path).map_err(|e| e.to_string()),
    }
}

fn name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}
