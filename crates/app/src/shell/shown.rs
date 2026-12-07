//! How the app writes a folder, a notebook, and a time for a person to read.
use chrono::{DateTime, Local};
use std::collections::HashMap;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use std::time::SystemTime;

/// The user's home folder, if the OS names one.
pub(super) fn home() -> Option<PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
    (!home.is_empty()).then(|| PathBuf::from(home))
}

/// `dir` under the home folder as `~`, and without the `\\?\` a resolved Windows path starts with.
pub(super) fn folder(dir: &Path, home: Option<&Path>) -> String {
    let strip = |p: &Path| {
        let s = p.to_string_lossy();
        s.strip_prefix(r"\\?\").unwrap_or(&s).to_owned()
    };
    let full = strip(dir);
    let home = home.map(strip);
    match home.as_deref().map(|h| Path::new(&full).strip_prefix(h)) {
        Some(Ok(rest)) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(Ok(rest)) => {
            let norm: PathBuf = rest.components().collect();
            format!("~{MAIN_SEPARATOR}{}", norm.display())
        }
        _ => full,
    }
}

/// A notebook's name: the one the config gives it, else its folder's, and Home for the home folder.
pub(super) fn notebook(
    root: &Path,
    names: &HashMap<PathBuf, String>,
    home: Option<&Path>,
) -> String {
    if let Some(name) = names.get(root) {
        return name.clone();
    }
    if home == Some(root) {
        return "Home".to_owned();
    }
    let name = root.file_name().map(|n| n.to_string_lossy().into_owned());
    name.unwrap_or_else(|| folder(root, home))
}

/// When a file changed, as short as it can be next to `now`: the time today, Yesterday, the day this year, else
/// the day and the year.
pub(super) fn modified(time: SystemTime, now: DateTime<Local>) -> String {
    let at: DateTime<Local> = time.into();
    let (day, today) = (at.date_naive(), now.date_naive());
    if day >= today {
        at.format("%H:%M").to_string()
    } else if today.pred_opt() == Some(day) {
        "Yesterday".to_owned()
    } else if at.format("%Y").to_string() == now.format("%Y").to_string() {
        at.format("%-d %b").to_string()
    } else {
        at.format("%-d %b %Y").to_string()
    }
}

/// Why the note at `path` would not open, by its name: gone, or what the OS said.
pub(super) fn open_error(path: &Path, e: &std::io::Error) -> String {
    let name = path
        .file_stem()
        .unwrap_or(path.as_os_str())
        .to_string_lossy();
    match e.kind() {
        std::io::ErrorKind::NotFound => format!("\u{201c}{name}\u{201d} was moved or deleted."),
        _ => format!("\u{201c}{name}\u{201d} would not open: {e}"),
    }
}
