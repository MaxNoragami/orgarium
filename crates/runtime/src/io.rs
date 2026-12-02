//! Off-thread file I/O, content hashing, and atomic writes.
use crate::CanonicalPath;
use gpui::{App, BackgroundExecutor, Task};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// Run a blocking filesystem operation off the UI thread.
#[cfg(not(any(test, feature = "test-support")))]
pub async fn unblock<T: Send + 'static>(
    _bg: &BackgroundExecutor,
    f: impl FnOnce() -> T + Send + 'static,
) -> T {
    blocking::unblock(f).await
}

/// Run a blocking filesystem operation through GPUI's test dispatcher under test support.
#[cfg(any(test, feature = "test-support"))]
pub async fn unblock<T: Send + 'static>(
    bg: &BackgroundExecutor,
    f: impl FnOnce() -> T + Send + 'static,
) -> T {
    use blocking as _;
    crate::test_support::run_io(bg, f).await
}

/// Spawn a blocking filesystem operation off the UI thread and return a GPUI `Task`.
pub fn spawn_io<T: Send + 'static>(cx: &App, f: impl FnOnce() -> T + Send + 'static) -> Task<T> {
    let bg = cx.background_executor().clone();
    cx.spawn(async move |_| unblock(&bg, f).await)
}

/// SHA-256 hash of a file's raw bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ContentHash([u8; 32]);

/// Hash raw file bytes with SHA-256.
pub fn hash_bytes(bytes: &[u8]) -> ContentHash {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    ContentHash(hasher.finalize().into())
}

/// Read the note at `path`, returning `Ok(None)` when the file does not exist yet.
pub fn read_note(path: &CanonicalPath) -> io::Result<Option<(String, ContentHash)>> {
    match fs::read_to_string(path.as_path()) {
        Ok(text) => {
            let hash = hash_bytes(text.as_bytes());
            Ok(Some((text, hash)))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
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
    if let Some(conflict) = check_disk_base(path.as_path(), expected_base)? {
        return Ok(conflict);
    }
    let tmp = stage_temp(path.as_path(), text.as_bytes())?;
    on_staged();
    match check_disk_base(path.as_path(), expected_base) {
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
    if let Err(e) = fs::rename(&tmp, path.as_path()) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(WriteCheck::Written(hash_bytes(text.as_bytes())))
}

fn check_disk_base(
    path: &Path,
    expected_base: Option<ContentHash>,
) -> io::Result<Option<WriteCheck>> {
    let current = match fs::read(path) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let disk_hash = current.as_deref().map(hash_bytes);
    if disk_hash != expected_base {
        let disk_text = current.map(|b| String::from_utf8_lossy(&b).into_owned());
        return Ok(Some(WriteCheck::Conflict {
            disk_text,
            disk_hash,
        }));
    }
    Ok(None)
}

fn stage_temp(path: &Path, bytes: &[u8]) -> io::Result<std::path::PathBuf> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".orgarium.{}.{seq}.tmp", std::process::id()));
    let write_res = (|| -> io::Result<()> {
        let mut file = File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(tmp)
}

/// Write `bytes` to a unique temp file beside `path`, flush it to disk, and rename it over `path`.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = stage_temp(path, bytes)?;
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_and_write_revalidates_after_staging_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = CanonicalPath::resolve(&dir.path().join("note.org")).unwrap();
        fs::write(path.as_path(), "base").unwrap();
        let base = Some(hash_bytes(b"base"));

        let res = compare_and_write_inner(&path, base, "mine", || {
            fs::write(path.as_path(), "external-mid-write").unwrap();
        })
        .unwrap();

        assert_eq!(
            res,
            WriteCheck::Conflict {
                disk_text: Some("external-mid-write".into()),
                disk_hash: Some(hash_bytes(b"external-mid-write")),
            }
        );
        assert_eq!(
            fs::read_to_string(path.as_path()).unwrap(),
            "external-mid-write"
        );
        let leftovers: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "temp file must be cleaned up");
    }
}
