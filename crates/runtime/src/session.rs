//! Plain-text session persistence storing open note paths and carets across restarts.
use crate::io::{IoPool, WriterGate, atomic_write};
use crate::path::CanonicalPath;
use gpui::{Context, Task};
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// One open note and its caret offset saved in the session file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionEntry {
    pub path: CanonicalPath,
    pub caret: usize,
}

/// Serialized, latest-wins writer for the session file so concurrent writes never race and quit can await the final snapshot.
pub struct SessionWriter {
    io: IoPool,
    file: PathBuf,
    gate: Option<Arc<WriterGate>>,
    in_flight: bool,
    pending: Option<Vec<SessionEntry>>,
    _task: Option<Task<()>>,
    waiters: Vec<async_channel::Sender<()>>,
}

impl SessionWriter {
    pub fn new(file: PathBuf, io: IoPool) -> Self {
        Self {
            io,
            file,
            gate: None,
            in_flight: false,
            pending: None,
            _task: None,
            waiters: Vec::new(),
        }
    }

    pub fn with_gate(mut self, gate: Arc<WriterGate>) -> Self {
        self.gate = Some(gate);
        self
    }

    /// Queue `entries` to be written; if a write is already running, replaces any queued snapshot.
    pub fn enqueue(&mut self, entries: Vec<SessionEntry>, cx: &mut Context<Self>) {
        if self.in_flight {
            self.pending = Some(entries);
            return;
        }
        self.launch(entries, cx);
    }

    /// Queue `entries` and return a `Task` that resolves once the write finishes or `deadline` elapses.
    pub fn flush(
        &mut self,
        entries: Vec<SessionEntry>,
        deadline: std::time::Duration,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        self.enqueue(entries, cx);
        if !self.in_flight {
            return Task::ready(());
        }
        let (tx, rx) = async_channel::bounded(1);
        self.waiters.push(tx.clone());
        cx.spawn(async move |_, cx| {
            let _timer = cx.spawn(async move |cx| {
                cx.background_executor().timer(deadline).await;
                let _ = tx.try_send(());
            });
            let _ = rx.recv().await;
        })
    }

    fn launch(&mut self, entries: Vec<SessionEntry>, cx: &mut Context<Self>) {
        let (io, file, gate) = (self.io, self.file.clone(), self.gate.clone());
        self.in_flight = true;
        self._task = Some(cx.spawn(async move |this, cx| {
            if let Some(g) = gate {
                g.wait().await;
            }
            let bg = cx.background_executor().clone();
            let _ = io.run(&bg, move || save_session(&file, &entries)).await;
            let _ = this.update(cx, |w, cx| w.finish(cx));
        }));
    }

    fn finish(&mut self, cx: &mut Context<Self>) {
        self.in_flight = false;
        if let Some(next) = self.pending.take() {
            self.launch(next, cx);
        } else {
            for tx in self.waiters.drain(..) {
                let _ = tx.try_send(());
            }
        }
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
        let home = std::env::var_os("HOME")?;
        Some(PathBuf::from(home).join(".local/state/orgarium/session"))
    }
    #[cfg(windows)]
    {
        let dir = std::env::var_os("LOCALAPPDATA")?;
        Some(PathBuf::from(dir).join("orgarium").join("session"))
    }
    #[cfg(not(any(unix, windows)))]
    {
        None
    }
}

/// Write `entries` atomically as `<caret>\t<path>` lines.
pub fn save_session(file: &Path, entries: &[SessionEntry]) -> io::Result<()> {
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut out = String::new();
    for entry in entries {
        let _ = writeln!(out, "{}\t{}", entry.caret, entry.path.as_path().display());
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
        let Some((caret_str, path_str)) = line.split_once('\t') else {
            continue;
        };
        let Ok(caret) = caret_str.parse::<usize>() else {
            continue;
        };
        if path_str.is_empty() {
            continue;
        }
        if let Ok(path) = CanonicalPath::resolve(Path::new(path_str))
            && seen.insert(path.clone())
        {
            out.push(SessionEntry { path, caret });
        }
    }
    Ok(out)
}
