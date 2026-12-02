//! Resolved file paths and lossless single-line path encoding for session and IPC records.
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

/// Encode `path` losslessly into one line with no newlines, tabs, or non-ASCII bytes.
pub fn encode_path(path: &Path) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        encode_bytes(path.as_os_str().as_bytes())
    }
    #[cfg(windows)]
    {
        use std::fmt::Write as _;
        use std::os::windows::ffi::OsStrExt;
        if let Some(s) = path.to_str() {
            encode_bytes(s.as_bytes())
        } else {
            let mut out = String::from("w:");
            for u in path.as_os_str().encode_wide() {
                let _ = write!(out, "{u:04x}");
            }
            out
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        encode_bytes(path.to_string_lossy().as_bytes())
    }
}

/// Decode a single-line path produced by [`encode_path`].
pub fn decode_path(raw: &str) -> Option<PathBuf> {
    if raw.is_empty() {
        return None;
    }
    #[cfg(windows)]
    if let Some(hex) = raw.strip_prefix("w:") {
        use std::ffi::OsString;
        use std::os::windows::ffi::OsStringExt;
        if !hex.len().is_multiple_of(4) {
            return None;
        }
        let mut units = Vec::with_capacity(hex.len() / 4);
        for chunk in hex.as_bytes().chunks_exact(4) {
            units.push(u16::from_str_radix(std::str::from_utf8(chunk).ok()?, 16).ok()?);
        }
        return Some(PathBuf::from(OsString::from_wide(&units)));
    }
    let bytes = decode_bytes(raw)?;
    #[cfg(unix)]
    {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        Some(PathBuf::from(OsStr::from_bytes(&bytes)))
    }
    #[cfg(not(unix))]
    {
        Some(PathBuf::from(String::from_utf8(bytes).ok()?))
    }
}

fn encode_bytes(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        if b <= 0x20 || b >= 0x7f || b == b'%' {
            let _ = write!(out, "%{b:02X}");
        } else {
            out.push(b as char);
        }
    }
    out
}

fn decode_bytes(raw: &str) -> Option<Vec<u8>> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hi = (bytes.get(i + 1).copied()? as char).to_digit(16)?;
            let lo = (bytes.get(i + 2).copied()? as char).to_digit(16)?;
            out.push(((hi << 4) | lo) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    Some(out)
}
