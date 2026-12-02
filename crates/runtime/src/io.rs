//! Off-thread file I/O, SHA-256 hashing, and crash-atomic saves with best-effort conflict detection.
use crate::CanonicalPath;
use gpui::{App, BackgroundExecutor, Task};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// Run a blocking filesystem operation off the UI thread (or on GPUI's test dispatcher under test support).
pub async fn unblock<T: Send + 'static>(
    bg: &BackgroundExecutor,
    f: impl FnOnce() -> T + Send + 'static,
) -> T {
    #[cfg(any(test, feature = "test-support"))]
    {
        use blocking as _;
        crate::test_support::run_io(bg, f).await
    }
    #[cfg(not(any(test, feature = "test-support")))]
    {
        let _ = bg;
        blocking::unblock(f).await
    }
}

/// Spawn a blocking filesystem operation off the UI thread and return a GPUI `Task`.
pub fn spawn_io<T: Send + 'static>(cx: &App, f: impl FnOnce() -> T + Send + 'static) -> Task<T> {
    let bg = cx.background_executor().clone();
    cx.spawn(async move |_| unblock(&bg, f).await)
}

/// SHA-256 hash of a file's raw bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ContentHash([u8; 32]);

impl ContentHash {
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

/// Hash raw file bytes with SHA-256.
pub fn hash_bytes(bytes: &[u8]) -> ContentHash {
    ContentHash(Sha256::digest(bytes).into())
}

/// Read the note at `path`, returning `Ok(None)` when the file does not exist yet.
pub fn read_note(path: &CanonicalPath) -> io::Result<Option<(String, ContentHash)>> {
    match fs::read_to_string(path.as_path()) {
        Ok(text) => {
            let hash = hash_bytes(text.as_bytes());
            Ok(Some((text, hash)))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Read an existing note at `path`, preserving `NotFound` errors for navigation and history.
pub fn read_existing(path: &CanonicalPath) -> io::Result<(String, ContentHash)> {
    let text = fs::read_to_string(path.as_path())?;
    let hash = hash_bytes(text.as_bytes());
    Ok((text, hash))
}

/// Outcome of a hash-checked atomic write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WriteCheck {
    Written(ContentHash),
    Conflict {
        disk_text: Option<String>,
        disk_hash: Option<ContentHash>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    len: u64,
    modified: SystemTime,
    #[cfg(unix)]
    dev_ino: (u64, u64),
}

fn file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = fs::metadata(path).ok()?;
    #[cfg(unix)]
    let dev_ino = {
        use std::os::unix::fs::MetadataExt;
        (meta.dev(), meta.ino())
    };
    Some(FileStamp {
        len: meta.len(),
        modified: meta.modified().ok()?,
        #[cfg(unix)]
        dev_ino,
    })
}

/// Atomically write `text` to `path` only if the file on disk still matches `expected_base`.
pub fn compare_and_write(
    path: &CanonicalPath,
    expected_base: Option<ContentHash>,
    text: &str,
) -> io::Result<WriteCheck> {
    compare_and_write_inner(path, expected_base, text, || {})
}

fn compare_and_write_inner(
    path: &CanonicalPath,
    expected_base: Option<ContentHash>,
    text: &str,
    on_staged: impl FnOnce(),
) -> io::Result<WriteCheck> {
    let (p, bytes) = (path.as_path(), text.as_bytes());
    let Some(expected) = expected_base else {
        return create_new_atomic(p, bytes, on_staged);
    };
    let stamp_before = file_stamp(p);
    if let Some(conflict) = check_disk_base(p, Some(expected))? {
        return Ok(conflict);
    }
    let tmp = stage_temp(p, bytes)?;
    on_staged();
    if stamp_before.is_none() || stamp_before != file_stamp(p) {
        match check_disk_base(p, Some(expected)) {
            Ok(Some(conflict)) => {
                let _ = fs::remove_file(&tmp);
                return Ok(conflict);
            }
            Ok(None) => {}
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                return Err(e);
            }
        }
    }
    if let Err(e) = rename_with_retry(&tmp, p) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    sync_parent_dir(p);
    Ok(WriteCheck::Written(hash_bytes(bytes)))
}

fn create_new_atomic(
    path: &Path,
    bytes: &[u8],
    on_staged: impl FnOnce(),
) -> io::Result<WriteCheck> {
    if let Some(conflict) = check_disk_base(path, None)? {
        return Ok(conflict);
    }
    let tmp = stage_temp(path, bytes)?;
    on_staged();
    let res = fs::hard_link(&tmp, path);
    let _ = fs::remove_file(&tmp);
    match res {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::AlreadyExists => return disk_conflict(path),
        Err(e)
            if matches!(
                e.kind(),
                ErrorKind::Unsupported | ErrorKind::PermissionDenied | ErrorKind::CrossesDevices
            ) =>
        {
            match OpenOptions::new().write(true).create_new(true).open(path) {
                Ok(mut f) => {
                    f.write_all(bytes)?;
                    f.sync_all()?;
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => return disk_conflict(path),
                Err(e) => return Err(e),
            }
        }
        Err(e) => return Err(e),
    }
    sync_parent_dir(path);
    Ok(WriteCheck::Written(hash_bytes(bytes)))
}

fn read_raw(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn disk_conflict(path: &Path) -> io::Result<WriteCheck> {
    let current = read_raw(path)?;
    Ok(WriteCheck::Conflict {
        disk_hash: current.as_deref().map(hash_bytes),
        disk_text: current.map(|b| String::from_utf8_lossy(&b).into_owned()),
    })
}

fn check_disk_base(
    path: &Path,
    expected_base: Option<ContentHash>,
) -> io::Result<Option<WriteCheck>> {
    let current = read_raw(path)?;
    let disk_hash = current.as_deref().map(hash_bytes);
    if disk_hash == expected_base {
        return Ok(None);
    }
    Ok(Some(WriteCheck::Conflict {
        disk_hash,
        disk_text: current.map(|b| String::from_utf8_lossy(&b).into_owned()),
    }))
}

fn stage_temp(path: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let perms = fs::metadata(path).ok().map(|m| m.permissions());
    let pid = std::process::id();
    let (tmp, mut file) = (0..64)
        .find_map(|_| {
            let tmp = dir.join(format!(
                ".orgarium.{pid}.{}.tmp",
                TEMP_SEQ.fetch_add(1, Ordering::Relaxed)
            ));
            match OpenOptions::new().write(true).create_new(true).open(&tmp) {
                Ok(f) => Some(Ok((tmp, f))),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => None,
                Err(e) => Some(Err(e)),
            }
        })
        .unwrap_or_else(|| {
            Err(io::Error::new(
                ErrorKind::AlreadyExists,
                "could not allocate unique temp file",
            ))
        })?;
    let res = (|| -> io::Result<()> {
        if let Some(p) = perms {
            let _ = file.set_permissions(p);
        }
        file.write_all(bytes)?;
        file.sync_all()
    })();
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(tmp)
}

fn rename_with_retry(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(windows)]
    for ms in [0u64, 15, 40, 80] {
        if ms > 0 {
            std::thread::sleep(std::time::Duration::from_millis(ms));
        }
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == ErrorKind::PermissionDenied => continue,
            Err(e) => return Err(e),
        }
    }
    fs::rename(from, to)
}

fn sync_parent_dir(path: &Path) {
    #[cfg(unix)]
    if let Some(dir) = path.parent()
        && let Ok(f) = File::open(dir)
    {
        let _ = f.sync_all();
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// Write `bytes` to an exclusive temp file beside `path`, sync it, rename into place, and sync its parent.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = stage_temp(path, bytes)?;
    if let Err(e) = rename_with_retry(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    sync_parent_dir(path);
    Ok(())
}

#[cfg(test)]
#[path = "io_tests.rs"]
mod tests;
