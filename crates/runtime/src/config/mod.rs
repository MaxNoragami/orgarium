//! The user's `config.toml`, read and edited in place so comments survive. See `docs/notebooks.org`.
mod model;
mod nest;
mod parse;
mod write;

use crate::atomic_write;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Component, MAIN_SEPARATOR, Path, PathBuf};
use toml_edit::DocumentMut;

pub use model::{Config, ListedNotebook, Look, Place, Problem, Query, Removal, Sources, Tab};
pub use nest::{Nested, nested, resolve_folder};

/// A config file, and the home folder that `~` in it stands for.
#[derive(Clone, Debug)]
pub struct ConfigFile {
    pub path: PathBuf,
    pub home: Option<PathBuf>,
}

impl ConfigFile {
    /// The user's: `$XDG_CONFIG_HOME` or `~/.config` on Unix, `%APPDATA%` on Windows, then `orgarium/config.toml`.
    pub fn user() -> Option<Self> {
        let home = home_dir();
        let path = config_dir(home.as_deref())?.join("config.toml");
        Some(ConfigFile { path, home })
    }

    /// Read the config: empty if the file is missing, an `InvalidData` error saying where if it is wrong.
    pub fn load(&self) -> io::Result<Config> {
        Ok(self.parse(&self.read()?)?.config)
    }

    fn read(&self) -> io::Result<DocumentMut> {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        text.parse().map_err(|e| self.invalid(e))
    }

    fn write(&self, doc: &DocumentMut) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        atomic_write(&self.path, doc.to_string().as_bytes())
    }

    /// The folder a path in the file names.
    fn expand(&self, path: &str) -> PathBuf {
        let rest = path
            .strip_prefix('~')
            .filter(|r| r.is_empty() || r.starts_with(['/', MAIN_SEPARATOR]));
        let path = match (rest, &self.home) {
            (Some(rest), Some(home)) => home.join(rest.trim_start_matches(['/', MAIN_SEPARATOR])),
            _ => PathBuf::from(path),
        };
        let dir = self.path.parent().unwrap_or(Path::new(""));
        normalize(&dir.join(path))
    }

    /// How the file names `folder`: under the home folder as `~`, so the file reads the same on every machine.
    fn shown(&self, folder: &Path) -> io::Result<String> {
        let rest = self.home.as_ref().and_then(|h| folder.strip_prefix(h).ok());
        let shown = match rest {
            Some(rest) if rest.as_os_str().is_empty() => Some("~".to_owned()),
            Some(rest) => rest.to_str().map(|_| {
                let parts: Vec<_> = rest
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect();
                format!("~/{}", parts.join("/"))
            }),
            None => folder.to_str().map(str::to_owned),
        };
        shown.ok_or_else(|| {
            io::Error::new(
                ErrorKind::InvalidInput,
                format!(
                    "{}: a TOML file can only name a folder in UTF-8",
                    folder.display()
                ),
            )
        })
    }

    fn invalid(&self, msg: impl std::fmt::Display) -> io::Error {
        io::Error::new(
            ErrorKind::InvalidData,
            format!("{}: {msg}", self.path.display()),
        )
    }
}

fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::ParentDir => _ = out.pop(),
            Component::CurDir => {}
            c => out.push(c),
        }
    }
    out
}

fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    let home = std::env::var_os("USERPROFILE");
    #[cfg(not(windows))]
    let home = std::env::var_os("HOME");
    home.filter(|h| !h.is_empty()).map(PathBuf::from)
}

fn config_dir(home: Option<&Path>) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        // Windows keeps settings in the roaming app data folder, not under the home folder.
        let _ = home;
        Some(PathBuf::from(std::env::var_os("APPDATA")?).join("orgarium"))
    }
    #[cfg(not(windows))]
    match std::env::var_os("XDG_CONFIG_HOME").filter(|d| !d.is_empty()) {
        Some(dir) => Some(PathBuf::from(dir).join("orgarium")),
        None => Some(home?.join(".config/orgarium")),
    }
}
