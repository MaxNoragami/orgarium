//! Single-instance process coordination via a lifetime kernel file lock and local socket hand-off.
use crate::path::{CanonicalPath, decode_path, encode_path};
use interprocess::local_socket::{ListenerOptions, Name, prelude::*};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const HANDOFF_TIMEOUT: Duration = Duration::from_millis(500);
const POLL_STEP: Duration = Duration::from_millis(10);

/// Result of attempting to become (or hand off to) the single running Orgarium process.
pub enum InstanceRole {
    /// This process owns the kernel lock and accepts secondary launch requests on `incoming`.
    Primary {
        guard: InstanceGuard,
        incoming: async_channel::Receiver<CanonicalPath>,
    },
    /// Another running process accepted the paths; this process should exit cleanly.
    HandedOff,
    /// Lock or socket setup failed (for example in a strict sandbox); run standalone.
    Standalone,
}

/// Holds the lifetime kernel lock and joins the listener thread before unlinking and releasing the lock.
pub struct InstanceGuard {
    listener_thread: Option<JoinHandle<()>>,
    sock_path: Option<PathBuf>,
    sock_name: Name<'static>,
    _lock: File,
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        let deadline = Instant::now() + HANDOFF_TIMEOUT;
        if let Ok(mut stream) = LocalSocketStream::connect(self.sock_name.borrow()) {
            let _ = stream.set_nonblocking(true);
            let _ = write_all_until(&mut stream, b"shutdown\n", deadline);
        }
        if let Some(handle) = self.listener_thread.take() {
            let _ = handle.join();
        }
        if let Some(path) = &self.sock_path {
            let _ = fs::remove_file(path);
        }
    }
}

/// Coordinates single-instance launch hand-off per user.
pub struct SingleInstance;

impl SingleInstance {
    /// Acquire the default per-user runtime directory lock or hand `paths` off in one request.
    pub fn acquire(paths: &[CanonicalPath]) -> InstanceRole {
        Self::acquire_in(&default_runtime_dir(), paths)
    }

    /// Acquire the lock in `dir` (used directly by isolated tests) or hand `paths` off to its owner.
    pub fn acquire_in(dir: &Path, paths: &[CanonicalPath]) -> InstanceRole {
        if fs::create_dir_all(dir).is_err() {
            return InstanceRole::Standalone;
        }
        let Ok(lock_file) = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(dir.join("orgarium.lock"))
        else {
            return InstanceRole::Standalone;
        };
        match lock_file.try_lock() {
            Ok(()) => start_primary(dir, lock_file),
            Err(TryLockError::WouldBlock) => hand_off(dir, paths),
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
        .reclaim_name(false)
        .create_sync()
    else {
        return InstanceRole::Standalone;
    };
    let (tx, rx) = async_channel::unbounded();
    let Ok(handle) = std::thread::Builder::new()
        .name("orgarium-ipc".into())
        .spawn(move || serve_loop(listener, tx))
    else {
        if let Some(p) = &sock_path {
            let _ = fs::remove_file(p);
        }
        return InstanceRole::Standalone;
    };
    InstanceRole::Primary {
        guard: InstanceGuard {
            listener_thread: Some(handle),
            sock_path,
            sock_name,
            _lock: lock_file,
        },
        incoming: rx,
    }
}

fn serve_loop(listener: LocalSocketListener, tx: async_channel::Sender<CanonicalPath>) {
    for mut conn in listener.incoming().flatten() {
        let _ = conn.set_nonblocking(true);
        let deadline = Instant::now() + HANDOFF_TIMEOUT;
        let Ok(line) = read_line_until(&mut conn, deadline) else {
            continue;
        };
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed == "shutdown" {
            break;
        }
        if let Some(rest) = trimmed.strip_prefix("open") {
            for raw in rest.split('\t').filter(|s| !s.is_empty()) {
                if let Some(decoded) = decode_path(raw)
                    && let Ok(canon) = CanonicalPath::resolve(&decoded)
                {
                    let _ = tx.try_send(canon);
                }
            }
            let _ = write_all_until(&mut conn, b"ok\n", deadline);
        }
    }
}

fn hand_off(dir: &Path, paths: &[CanonicalPath]) -> InstanceRole {
    let Ok((sock_name, _)) = socket_name(dir) else {
        return InstanceRole::Standalone;
    };
    let deadline = Instant::now() + HANDOFF_TIMEOUT;
    let mut stream = loop {
        match LocalSocketStream::connect(sock_name.borrow()) {
            Ok(s) => break s,
            Err(_) if Instant::now() < deadline => std::thread::sleep(POLL_STEP),
            Err(_) => return InstanceRole::Standalone,
        }
    };
    if send_open(&mut stream, paths, deadline).is_ok() {
        InstanceRole::HandedOff
    } else {
        InstanceRole::Standalone
    }
}

fn send_open(
    stream: &mut LocalSocketStream,
    paths: &[CanonicalPath],
    deadline: Instant,
) -> io::Result<()> {
    stream.set_nonblocking(true)?;
    let mut payload = String::from("open");
    for path in paths {
        payload.push('\t');
        payload.push_str(&encode_path(path.as_path()));
    }
    payload.push('\n');
    write_all_until(stream, payload.as_bytes(), deadline)?;
    let reply = read_line_until(stream, deadline)?;
    if reply.trim() == "ok" {
        Ok(())
    } else {
        Err(io::Error::other("unexpected ipc reply"))
    }
}

fn write_all_until(
    stream: &mut LocalSocketStream,
    mut buf: &[u8],
    deadline: Instant,
) -> io::Result<()> {
    while !buf.is_empty() {
        match stream.write(buf) {
            Ok(0) => return Err(io::Error::from(ErrorKind::WriteZero)),
            Ok(n) => buf = &buf[n..],
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return Err(io::Error::from(ErrorKind::TimedOut));
                }
                std::thread::sleep(POLL_STEP);
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn read_line_until(stream: &mut LocalSocketStream, deadline: Instant) -> io::Result<String> {
    let mut out = Vec::with_capacity(256);
    let mut byte = [0u8; 1];
    loop {
        match stream.read(&mut byte) {
            Ok(0) => break,
            Ok(_) => {
                out.push(byte[0]);
                if byte[0] == b'\n' || out.len() >= 1024 * 1024 {
                    break;
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return Err(io::Error::from(ErrorKind::TimedOut));
                }
                std::thread::sleep(POLL_STEP);
            }
            Err(e) => return Err(e),
        }
    }
    String::from_utf8(out).map_err(|_| io::Error::new(ErrorKind::InvalidData, "invalid utf-8"))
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
