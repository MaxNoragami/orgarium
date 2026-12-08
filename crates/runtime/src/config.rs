//! The user's `config.toml`, read and edited in place so comments survive. See `docs/notebooks.org`.
use crate::atomic_write;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Component, MAIN_SEPARATOR, Path, PathBuf};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, value};

/// What the config says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    pub notebooks: Vec<ListedNotebook>,
}

/// A `[[notebook]]` entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedNotebook {
    /// The folder: `~` expanded, a relative path taken from the config's folder, `.` and `..` resolved.
    pub path: PathBuf,
    /// The name the user gave it, if any. Without one, the app shows the folder's name.
    pub name: Option<String>,
    /// The theme the user named, if any: the app says what a name means.
    pub theme: Option<String>,
}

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
        self.config(&self.read()?)
    }

    /// List `folder` as a notebook, unless it is listed already. True if the file changed.
    /// An `InvalidInput` error, writing nothing, if it is inside a listed notebook or holds one.
    pub fn add_notebook(&self, folder: &Path) -> io::Result<bool> {
        let mut doc = self.read()?;
        let folder = normalize(folder);
        let mut paths: Vec<_> = self
            .config(&doc)?
            .notebooks
            .into_iter()
            .map(|n| resolve_folder(&n.path))
            .collect();
        let resolved = resolve_folder(&folder);
        if paths.contains(&resolved) {
            return Ok(false);
        }
        paths.push(resolved.clone());
        let pairs = nested(&paths);
        if let Some(pair) = pairs
            .iter()
            .find(|p| p.inner == resolved || p.outer == resolved)
        {
            let msg = if pair.inner == resolved {
                format!(
                    "{} is inside the notebook {}",
                    folder.display(),
                    pair.outer.display()
                )
            } else {
                format!(
                    "{} holds the notebook {}",
                    folder.display(),
                    pair.inner.display()
                )
            };
            let msg = format!("{msg}, and notebooks do not nest");
            return Err(io::Error::new(ErrorKind::InvalidInput, msg));
        }
        let mut entry = Table::new();
        entry.insert("path", value(self.shown(&folder)?));
        let list = doc
            .entry("notebook")
            .or_insert(Item::ArrayOfTables(ArrayOfTables::new()));
        list.as_array_of_tables_mut()
            .expect("checked by config()")
            .push(entry);
        self.write(&doc).map(|()| true)
    }

    /// Remove every listing of `folder`. True if the file changed.
    pub fn remove_notebook(&self, folder: &Path) -> io::Result<bool> {
        let mut doc = self.read()?;
        self.config(&doc)?;
        let folder = normalize(folder);
        let Some(list) = doc
            .get_mut("notebook")
            .and_then(Item::as_array_of_tables_mut)
        else {
            return Ok(false);
        };
        let before = list.len();
        list.retain(|t| {
            t.get("path").and_then(Item::as_str).map(|p| self.expand(p)) != Some(folder.clone())
        });
        if list.len() == before {
            return Ok(false);
        }
        self.write(&doc).map(|()| true)
    }

    /// Name the listed notebook in `folder`, or take its name away with none. True if the file changed.
    pub fn set_name(&self, folder: &Path, name: Option<&str>) -> io::Result<bool> {
        let mut doc = self.read()?;
        self.config(&doc)?;
        let folder = normalize(folder);
        let Some(list) = doc
            .get_mut("notebook")
            .and_then(Item::as_array_of_tables_mut)
        else {
            return Ok(false);
        };
        let mut changed = false;
        for t in list.iter_mut() {
            if t.get("path").and_then(Item::as_str).map(|p| self.expand(p)) != Some(folder.clone())
            {
                continue;
            }
            let now = t.get("name").and_then(Item::as_str);
            if now == name {
                continue;
            }
            match name {
                Some(name) => _ = t.insert("name", value(name)),
                None => _ = t.remove("name"),
            }
            changed = true;
        }
        if !changed {
            return Ok(false);
        }
        self.write(&doc).map(|()| true)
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

    fn config(&self, doc: &DocumentMut) -> io::Result<Config> {
        let notebooks = match doc.get("notebook") {
            None => Vec::new(),
            Some(Item::ArrayOfTables(list)) => list
                .iter()
                .enumerate()
                .map(|(i, t)| self.notebook(i + 1, t))
                .collect::<io::Result<_>>()?,
            Some(_) => {
                return Err(self.invalid("notebook: write each notebook as a [[notebook]] table"));
            }
        };
        Ok(Config { notebooks })
    }

    fn notebook(&self, n: usize, t: &Table) -> io::Result<ListedNotebook> {
        let path = match t.get("path").map(Item::as_str) {
            Some(Some(path)) if !path.is_empty() => path,
            Some(Some(_)) => return Err(self.invalid(format!("notebook {n}: path is empty"))),
            Some(None) => return Err(self.invalid(format!("notebook {n}: path is not a string"))),
            None => return Err(self.invalid(format!("notebook {n}: path is missing"))),
        };
        let text = |key: &str| match t.get(key).map(Item::as_str) {
            None => Ok(None),
            Some(Some(text)) => Ok(Some(text.to_owned())),
            Some(None) => Err(self.invalid(format!("notebook {n}: {key} is not a string"))),
        };
        Ok(ListedNotebook {
            path: self.expand(path),
            name: text("name")?,
            theme: text("theme")?,
        })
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

/// Two listed folders, one inside the other. Notebooks do not nest, so the inner one is to become a view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nested {
    pub outer: PathBuf,
    pub inner: PathBuf,
}

impl std::fmt::Display for Nested {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the notebook {} is inside the notebook {}, and notebooks do not nest",
            self.inner.display(),
            self.outer.display()
        )
    }
}

/// Every pair of `folders` where one is inside the other, in the order listed, as [`resolve_folder`] gives them.
/// Folders compare by whole components, so `notes2` is not inside `notes`; a folder listed twice does not nest.
pub fn nested(folders: &[PathBuf]) -> Vec<Nested> {
    let folders: Vec<_> = folders.iter().map(|f| resolve_folder(f)).collect();
    let mut pairs = Vec::new();
    for (i, a) in folders.iter().enumerate() {
        for b in &folders[i + 1..] {
            let (outer, inner) = if a == b {
                continue;
            } else if b.starts_with(a) {
                (a, b)
            } else if a.starts_with(b) {
                (b, a)
            } else {
                continue;
            };
            pairs.push(Nested {
                outer: outer.clone(),
                inner: inner.clone(),
            });
        }
    }
    pairs
}

/// `folder` with `.` and `..` resolved, then symbolic links: those of its nearest existing ancestor, the rest
/// appended as written, so a folder not made yet resolves too. Two spellings of one folder resolve alike.
pub fn resolve_folder(folder: &Path) -> PathBuf {
    let folder = normalize(&std::path::absolute(folder).unwrap_or_else(|_| folder.to_path_buf()));
    for base in folder.ancestors() {
        if let Ok(real) = crate::canonicalize(base) {
            let rest = folder.strip_prefix(base).expect("an ancestor");
            return if rest.as_os_str().is_empty() {
                real
            } else {
                real.join(rest)
            };
        }
    }
    folder
}

/// `.` and `..` resolved without touching the disk.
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
