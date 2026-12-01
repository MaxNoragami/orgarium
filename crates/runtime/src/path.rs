//! Resolved file paths so symbolic links and their target notes compare equal.
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

/// A note's path with symbolic links resolved, or its parent folder resolved when the file does not exist yet.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CanonicalPath(PathBuf);

impl CanonicalPath {
    /// Resolve `path` to its canonical file location.
    pub fn resolve(path: &Path) -> io::Result<Self> {
        let abs = std::path::absolute(path)?;
        if let Ok(real) = std::fs::canonicalize(&abs) {
            return Ok(Self(real));
        }
        let dir = abs.parent().and_then(|d| std::fs::canonicalize(d).ok());
        match (dir, abs.file_name()) {
            (Some(dir), Some(name)) => Ok(Self(dir.join(name))),
            _ => Ok(Self(abs)),
        }
    }

    pub fn as_path(&self) -> &Path {
        &self.0
    }

    pub fn into_path_buf(self) -> PathBuf {
        self.0
    }

    pub fn file_stem(&self) -> String {
        self.0
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

impl AsRef<Path> for CanonicalPath {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl std::borrow::Borrow<Path> for CanonicalPath {
    fn borrow(&self) -> &Path {
        &self.0
    }
}

impl fmt::Display for CanonicalPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.display())
    }
}
