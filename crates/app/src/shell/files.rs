//! File operations for the notebook page: name checks, rename, new notes and folders, trash.
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

const RESERVED_WIN_NAMES: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Errors if `name` is not a valid file name on Windows, macOS, or Linux.
pub(super) fn check_name(name: &str) -> Result<&str, String> {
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
    } else if RESERVED_WIN_NAMES.contains(&stem.as_str()) {
        Err(format!("Windows keeps the name {name:?} for itself."))
    } else {
        Ok(name)
    }
}

/// The path after renaming `path` to `name`. Notes get `.org` added if missing.
pub(super) fn renamed_path(path: &Path, name: &str, note: bool) -> Result<PathBuf, String> {
    let name = check_name(name)?;
    let org = name.to_ascii_lowercase().ends_with(".org");
    let name = if note && !org {
        format!("{name}.org")
    } else {
        name.to_owned()
    };
    Ok(path.with_file_name(name))
}

/// Fails if `to` exists, unless only the case differs.
pub(super) fn rename_no_overwrite(from: &Path, to: &Path) -> io::Result<()> {
    let same = from.to_string_lossy().to_lowercase() == to.to_string_lossy().to_lowercase();
    if to.exists() && !same {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} is there already", name(to)),
        ));
    }
    fs::rename(from, to)
}

/// Creates an empty `Untitled.org` in `dir`, or `Untitled N.org` if taken.
pub(super) fn create_untitled(dir: &Path) -> io::Result<PathBuf> {
    first_free(dir, "Untitled", ".org", |path| {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map(drop)
    })
}

/// Creates `Untitled folder` in `dir`, or `Untitled folder N` if taken.
pub(super) fn create_folder(dir: &Path) -> io::Result<PathBuf> {
    first_free(dir, "Untitled folder", "", |path| fs::create_dir(path))
}

/// Runs `create` on `stem` + `ext` in `dir`, then on `stem 2` + `ext` and on, until one is not taken.
fn first_free(
    dir: &Path,
    stem: &str,
    ext: &str,
    create: impl Fn(&Path) -> io::Result<()>,
) -> io::Result<PathBuf> {
    for n in 1.. {
        let path = match n {
            1 => dir.join(format!("{stem}{ext}")),
            n => dir.join(format!("{stem} {n}{ext}")),
        };
        match create(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!("a free name comes before the numbers run out")
}

/// Moves `path` to the OS trash, or into `bin` when a test sets one.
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
