//! Lossless plain-text session persistence storing open note paths and carets across restarts.
use crate::io::{atomic_write, unblock};
use crate::path::{CanonicalPath, decode_path, encode_path};
use gpui::{Context, Task};
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// One open note and its caret offset saved in the session file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionEntry {
    pub path: CanonicalPath,
    pub caret: usize,
}

/// Latest-wins background writer for the session file.
pub struct SessionWriter {
    file: PathBuf,
    in_flight: bool,
    pending: Option<Vec<SessionEntry>>,
    _task: Option<Task<()>>,
    done: Option<async_channel::Sender<()>>,
}

impl SessionWriter {
    pub fn new(file: PathBuf) -> Self {
        Self {
            file,
            in_flight: false,
            pending: None,
            _task: None,
            done: None,
        }
    }

    /// Queue `entries` to write; replaces any unstarted snapshot while a write is in flight.
    pub fn enqueue(&mut self, entries: Vec<SessionEntry>, cx: &mut Context<Self>) {
        if self.in_flight {
            self.pending = Some(entries);
        } else {
            self.launch(entries, cx);
        }
    }

    /// Queue `entries` and wait for the write to finish or `deadline` to elapse.
    pub fn flush(
        &mut self,
        entries: Vec<SessionEntry>,
        deadline: Duration,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        self.enqueue(entries, cx);
        let (tx, rx) = async_channel::bounded(1);
        self.done = Some(tx.clone());
        cx.spawn(async move |_, cx| {
            let _timer = cx.spawn(async move |cx| {
                cx.background_executor().timer(deadline).await;
                let _ = tx.try_send(());
            });
            let _ = rx.recv().await;
        })
    }

    fn launch(&mut self, entries: Vec<SessionEntry>, cx: &mut Context<Self>) {
        let file = self.file.clone();
        self.in_flight = true;
        self._task = Some(cx.spawn(async move |this, cx| {
            let bg = cx.background_executor().clone();
            let _ = unblock(&bg, move || save_session(&file, &entries)).await;
            let _ = this.update(cx, |w, cx| {
                w.in_flight = false;
                if let Some(next) = w.pending.take() {
                    w.launch(next, cx);
                } else if let Some(tx) = w.done.take() {
                    let _ = tx.try_send(());
                }
            });
        }));
    }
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
        Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/state/orgarium/session"))
    }
    #[cfg(windows)]
    {
        Some(
            PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
                .join("orgarium")
                .join("session"),
        )
    }
    #[cfg(not(any(unix, windows)))]
    {
        None
    }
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
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for line in raw.lines() {
        let Some((caret_str, encoded)) = line.split_once('\t') else {
            continue;
        };
        let (Ok(caret), Some(decoded)) = (caret_str.parse::<usize>(), decode_path(encoded)) else {
            continue;
        };
        if let Ok(path) = CanonicalPath::resolve(&decoded)
            && seen.insert(path.clone())
        {
            out.push(SessionEntry { path, caret });
        }
    }
    Ok(out)
}
