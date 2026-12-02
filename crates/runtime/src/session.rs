//! Lossless plain-text session persistence storing open note paths and carets across restarts.
use crate::io::{atomic_write, unblock};
use crate::path::{CanonicalPath, decode_path, encode_path};
use gpui::{BackgroundExecutor, Task};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::{fs, io};

/// One open note and its caret offset saved in the session file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionEntry {
    pub path: CanonicalPath,
    pub caret: usize,
}

type WriterState = Arc<Mutex<(bool, Option<Vec<SessionEntry>>)>>;

struct ClearInFlight(WriterState);
impl Drop for ClearInFlight {
    fn drop(&mut self) {
        self.0.lock().unwrap().0 = false;
    }
}

/// Latest-wins background writer for the session file.
pub struct SessionWriter {
    file: PathBuf,
    state: WriterState,
    task: Option<Task<()>>,
}

impl SessionWriter {
    pub fn new(file: PathBuf) -> Self {
        Self {
            file,
            state: Arc::new(Mutex::new((false, None))),
            task: None,
        }
    }

    /// Queue `entries` to write; replaces any unstarted snapshot while a write is in flight.
    pub fn enqueue(&mut self, entries: Vec<SessionEntry>, bg: &BackgroundExecutor) {
        let mut st = self.state.lock().unwrap();
        st.1 = Some(entries);
        if st.0 {
            return;
        }
        st.0 = true;
        drop(st);
        let (file, state, bg_loop) = (self.file.clone(), Arc::clone(&self.state), bg.clone());
        self.task = Some(bg.spawn(async move {
            let _guard = ClearInFlight(Arc::clone(&state));
            loop {
                let next = state.lock().unwrap().1.take();
                let Some(batch) = next else { break };
                let f = file.clone();
                let _ = unblock(&bg_loop, move || save_session(&f, &batch)).await;
            }
        }));
    }

    /// Queue `entries` and return a task that completes once the latest snapshot is on disk.
    pub fn flush(&mut self, entries: Vec<SessionEntry>, bg: &BackgroundExecutor) -> Task<()> {
        self.enqueue(entries, bg);
        self.task.take().unwrap_or_else(|| Task::ready(()))
    }
}

/// Default per-user session file (`$XDG_STATE_HOME/orgarium/session` on Unix).
pub fn default_session_path() -> Option<PathBuf> {
    #[cfg(unix)]
    if let Some(dir) = std::env::var_os("XDG_STATE_HOME")
        && !dir.is_empty()
    {
        return Some(PathBuf::from(dir).join("orgarium/session"));
    }
    #[cfg(unix)]
    return Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/state/orgarium/session"));
    #[cfg(windows)]
    return Some(
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("orgarium")
            .join("session"),
    );
    #[cfg(not(any(unix, windows)))]
    None
}

/// Write `entries` atomically as `<caret>\t<encoded_path>` lines.
pub fn save_session(file: &Path, entries: &[SessionEntry]) -> io::Result<()> {
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut out = String::new();
    for entry in entries {
        let _ = writeln!(
            out,
            "{}\t{}",
            entry.caret,
            encode_path(entry.path.as_path())
        );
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
    let (mut out, mut seen) = (Vec::new(), std::collections::HashSet::new());
    for line in raw.lines() {
        if let Some((c, enc)) = line.split_once('\t')
            && let (Ok(caret), Some(dec)) = (c.parse(), decode_path(enc))
            && let Ok(path) = CanonicalPath::resolve(&dec)
            && seen.insert(path.clone())
        {
            out.push(SessionEntry { path, caret });
        }
    }
    Ok(out)
}
