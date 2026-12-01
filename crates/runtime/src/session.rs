//! Plain-text session persistence storing open note paths and carets across restarts.
use crate::io::atomic_write;
use crate::path::CanonicalPath;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// One open note and its caret offset saved in the session file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionEntry {
    pub path: CanonicalPath,
    pub caret: usize,
}

/// Default per-user session file (`$XDG_STATE_HOME/orgarium/session` on Unix).
pub fn default_session_path() -> Option<PathBuf> {
    #[cfg(unix)]
    {
        if let Some(dir) = std::env::var_os("XDG_STATE_HOME")
            && !dir.is_empty()
        {
            return Some(PathBuf::from(dir).join("orgarium/session"));
        }
        let home = std::env::var_os("HOME")?;
        Some(PathBuf::from(home).join(".local/state/orgarium/session"))
    }
    #[cfg(windows)]
    {
        let dir = std::env::var_os("LOCALAPPDATA")?;
        Some(PathBuf::from(dir).join("orgarium").join("session"))
    }
    #[cfg(not(any(unix, windows)))]
    {
        None
    }
}

/// Write `entries` atomically as `<caret>\t<path>` lines.
pub fn save_session(file: &Path, entries: &[SessionEntry]) -> io::Result<()> {
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut out = String::new();
    for entry in entries {
        let _ = writeln!(out, "{}\t{}", entry.caret, entry.path.as_path().display());
    }
    atomic_write(file, out.as_bytes())
}

/// Read saved session entries from `file`; returns an empty list if the file does not exist.
pub fn load_session(file: &Path) -> io::Result<Vec<SessionEntry>> {
    let raw = match fs::read_to_string(file) {
        Ok(s) => s,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut out = Vec::new();
    for line in raw.lines() {
        let Some((caret_str, path_str)) = line.split_once('\t') else {
            continue;
        };
        let Ok(caret) = caret_str.parse::<usize>() else {
            continue;
        };
        if path_str.is_empty() {
            continue;
        }
        if let Ok(path) = CanonicalPath::resolve(Path::new(path_str)) {
            out.push(SessionEntry { path, caret });
        }
    }
    Ok(out)
}
