//! Single-instance process coordination via a lifetime kernel file lock and local socket hand-off.
use crate::path::{CanonicalPath, decode_path, encode_path};
use interprocess::local_socket::{ListenerOptions, Name, prelude::*};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const CONNECT_RETRY_LIMIT: Duration = Duration::from_millis(500);
const CONNECT_RETRY_STEP: Duration = Duration::from_millis(15);

/// Result of attempting to become (or hand off to) the single running Orgarium process.
pub enum InstanceRole {
    /// This process owns the kernel lock and accepts secondary launch requests on `incoming`.
    Primary {
        guard: InstanceGuard,
        incoming: async_channel::Receiver<CanonicalPath>,
    },
    /// Another running process accepted the path; this process should exit cleanly.
    HandedOff,
    /// Lock or socket setup failed (for example in a strict sandbox); run standalone.
    Standalone,
}

/// Holds the lifetime kernel lock and cleans up the local socket and listener thread on drop.
pub struct InstanceGuard {
    _lock: File,
    sock_path: Option<PathBuf>,
    sock_name: Name<'static>,
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        if let Ok(mut stream) = LocalSocketStream::connect(self.sock_name.borrow()) {
            let _ = writeln!(stream, "shutdown");
            let _ = stream.flush();
        }
        if let Some(path) = &self.sock_path {
            let _ = fs::remove_file(path);
        }
    }
}

/// Coordinates single-instance launch hand-off per user.
pub struct SingleInstance;

impl SingleInstance {
    /// Acquire the default per-user runtime directory lock or hand `path` off to the running instance.
    pub fn acquire(path: &CanonicalPath) -> InstanceRole {
        Self::acquire_in(&default_runtime_dir(), path)
    }

    /// Acquire the lock in `dir` (used directly by isolated tests) or hand `path` off to its owner.
    pub fn acquire_in(dir: &Path, path: &CanonicalPath) -> InstanceRole {
        if fs::create_dir_all(dir).is_err() {
            return InstanceRole::Standalone;
        }
        let lock_path = dir.join("orgarium.lock");
        let Ok(lock_file) = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&lock_path)
        else {
            return InstanceRole::Standalone;
        };
        match lock_file.try_lock() {
            Ok(()) => start_primary(dir, lock_file),
            Err(TryLockError::WouldBlock) => hand_off(dir, path),
            Err(TryLockError::Error(_)) => InstanceRole::Standalone,
        }
    }
}

fn start_primary(dir: &Path, lock_file: File) -> InstanceRole {
    let Ok((sock_name, sock_path)) = socket_name(dir) else {
        return InstanceRole::Standalone;
    };
    if let Some(p) = &sock_path {
        let _ = fs::remove_file(p);
    }
    let Ok(listener) = ListenerOptions::new()
        .name(sock_name.borrow())
        .create_sync()
    else {
        return InstanceRole::Standalone;
    };
    let (tx, rx) = async_channel::unbounded();
    let spawned = std::thread::Builder::new()
        .name("orgarium-ipc".into())
        .spawn(move || serve_loop(listener, tx));
    if spawned.is_err() {
        return InstanceRole::Standalone;
    }
    InstanceRole::Primary {
        guard: InstanceGuard {
            _lock: lock_file,
            sock_path,
            sock_name,
        },
        incoming: rx,
    }
}

fn serve_loop(listener: LocalSocketListener, tx: async_channel::Sender<CanonicalPath>) {
    for conn in listener.incoming().flatten() {
        let mut reader = BufReader::new(conn);
        let mut line = String::new();
        if reader.read_line(&mut line).is_err() {
            continue;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed == "shutdown" {
            break;
        }
        if let Some(raw) = trimmed.strip_prefix("open\t")
            && let Some(decoded) = decode_path(raw)
            && let Ok(canon) = CanonicalPath::resolve(&decoded)
        {
            let _ = tx.try_send(canon);
            let mut stream = reader.into_inner();
            let _ = writeln!(stream, "ok");
            let _ = stream.flush();
        }
    }
}

fn hand_off(dir: &Path, path: &CanonicalPath) -> InstanceRole {
    let Ok((sock_name, _)) = socket_name(dir) else {
        return InstanceRole::Standalone;
    };
    let deadline = Instant::now() + CONNECT_RETRY_LIMIT;
    let stream = loop {
        match LocalSocketStream::connect(sock_name.borrow()) {
            Ok(s) => break s,
            Err(_) if Instant::now() < deadline => std::thread::sleep(CONNECT_RETRY_STEP),
            Err(_) => return InstanceRole::Standalone,
        }
    };
    if send_open(stream, path).is_ok() {
        InstanceRole::HandedOff
    } else {
        InstanceRole::Standalone
    }
}

fn send_open(mut stream: LocalSocketStream, path: &CanonicalPath) -> io::Result<()> {
    writeln!(stream, "open\t{}", encode_path(path.as_path()))?;
    stream.flush()?;
    let mut reader = BufReader::new(stream);
    let mut reply = String::new();
    reader.read_line(&mut reply)?;
    if reply.trim() == "ok" {
        Ok(())
    } else {
        Err(io::Error::other("unexpected ipc reply"))
    }
}

#[cfg(unix)]
fn socket_name(dir: &Path) -> io::Result<(Name<'static>, Option<PathBuf>)> {
    use interprocess::local_socket::GenericFilePath;
    let path = dir.join("orgarium.sock");
    let name = path.clone().to_fs_name::<GenericFilePath>()?.into_owned();
    Ok((name, Some(path)))
}

#[cfg(windows)]
fn socket_name(dir: &Path) -> io::Result<(Name<'static>, Option<PathBuf>)> {
    use interprocess::local_socket::GenericNamespaced;
    let hash = crate::hash_bytes(dir.to_string_lossy().as_bytes());
    let pipe = format!("orgarium-{:x?}", &hash);
    let name = pipe.to_ns_name::<GenericNamespaced>()?.into_owned();
    Ok((name, None))
}

fn default_runtime_dir() -> PathBuf {
    #[cfg(unix)]
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR")
        && !dir.is_empty()
    {
        return PathBuf::from(dir).join("orgarium");
    }
    let user = std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "user".into());
    std::env::temp_dir().join(format!("orgarium-{user}"))
}
