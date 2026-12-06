//! The notes opened lately, newest first, each with its caret, so a note opens again where it was left.
use crate::io::{atomic_write, unblock};
use crate::path::{decode_path, encode_path};
use gpui::{BackgroundExecutor, Task};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::{fs, io};

/// How many notes the list keeps.
pub const RECENT_LIMIT: usize = 100;

/// A note opened lately: its path with symbolic links resolved, and its caret's byte offset when last seen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentNote {
    pub path: PathBuf,
    pub caret: usize,
}

/// The list, newest first, each note once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecentNotes(pub Vec<RecentNote>);

impl RecentNotes {
    /// Put `path` first with `caret`, and drop what falls past [`RECENT_LIMIT`].
    pub fn opened(&mut self, path: &Path, caret: usize) {
        self.0.retain(|n| n.path != path);
        let path = path.to_path_buf();
        self.0.insert(0, RecentNote { path, caret });
        self.0.truncate(RECENT_LIMIT);
    }

    /// Keep `caret` for `path` where it stands in the list, or put it first if the list has lost it.
    pub fn left(&mut self, path: &Path, caret: usize) {
        match self.0.iter_mut().find(|n| n.path == path) {
            Some(note) => note.caret = caret,
            None => self.opened(path, caret),
        }
    }

    /// Take `path` off the list. True if it was on it.
    pub fn remove(&mut self, path: &Path) -> bool {
        let before = self.0.len();
        self.0.retain(|n| n.path != path);
        self.0.len() != before
    }

    /// `from` moved to `to`: a note there, or every note under a folder there, keeps its place under its new path.
    pub fn moved(&mut self, from: &Path, to: &Path) {
        for note in &mut self.0 {
            if let Ok(rest) = note.path.strip_prefix(from) {
                note.path = if rest.as_os_str().is_empty() {
                    to.to_path_buf()
                } else {
                    to.join(rest)
                };
            }
        }
    }

    /// Take `path` off the list, and every note under it if it is a folder. True if the list changed.
    pub fn remove_under(&mut self, path: &Path) -> bool {
        let before = self.0.len();
        self.0.retain(|n| !n.path.starts_with(path));
        self.0.len() != before
    }

    /// The caret `path` was left at, if the list has it.
    pub fn caret_of(&self, path: &Path) -> Option<usize> {
        self.0.iter().find(|n| n.path == path).map(|n| n.caret)
    }
}

#[derive(Default)]
struct WriterInner {
    in_flight: bool,
    pending: Option<Vec<RecentNote>>,
    waiters: Vec<async_channel::Sender<()>>,
}

struct ClearInFlight(Option<Arc<Mutex<WriterInner>>>);
impl Drop for ClearInFlight {
    fn drop(&mut self) {
        if let Some(state) = self.0.take()
            && let Ok(mut st) = state.lock()
        {
            st.in_flight = false;
            for tx in st.waiters.drain(..) {
                let _ = tx.try_send(());
            }
        }
    }
}

/// Latest-wins background writer for the list.
pub struct RecentWriter {
    file: PathBuf,
    state: Arc<Mutex<WriterInner>>,
    _task: Option<Task<()>>,
}

impl RecentWriter {
    pub fn new(file: PathBuf) -> Self {
        Self {
            file,
            state: Arc::new(Mutex::new(WriterInner::default())),
            _task: None,
        }
    }

    fn enqueue_inner(
        &mut self,
        entries: Vec<RecentNote>,
        waiter: Option<async_channel::Sender<()>>,
        bg: &BackgroundExecutor,
    ) {
        let mut st = self.state.lock().unwrap();
        st.pending = Some(entries);
        if let Some(tx) = waiter {
            st.waiters.push(tx);
        }
        if st.in_flight {
            return;
        }
        st.in_flight = true;
        drop(st);
        let (file, state, bg_loop) = (self.file.clone(), Arc::clone(&self.state), bg.clone());
        self._task = Some(bg.spawn(async move {
            let mut guard = ClearInFlight(Some(Arc::clone(&state)));
            loop {
                let batch = {
                    let mut st = state.lock().unwrap();
                    match st.pending.take() {
                        Some(batch) => batch,
                        None => {
                            st.in_flight = false;
                            for tx in st.waiters.drain(..) {
                                let _ = tx.try_send(());
                            }
                            guard.0 = None;
                            break;
                        }
                    }
                };
                let f = file.clone();
                let _ = unblock(&bg_loop, move || save_recent(&f, &batch)).await;
            }
            #[cfg(test)]
            tests::pause_before_exit().await;
        }));
    }

    /// Queue `entries` to write; replaces any unstarted snapshot while a write is in flight.
    pub fn enqueue(&mut self, entries: Vec<RecentNote>, bg: &BackgroundExecutor) {
        self.enqueue_inner(entries, None, bg);
    }

    /// Queue `entries` and return a task that completes once the latest snapshot is on disk.
    pub fn flush(&mut self, entries: Vec<RecentNote>, bg: &BackgroundExecutor) -> Task<()> {
        let (tx, rx) = async_channel::bounded(1);
        self.enqueue_inner(entries, Some(tx), bg);
        bg.spawn(async move {
            let _ = rx.recv().await;
        })
    }
}

/// Write `notes` atomically as `<caret>\t<encoded path>` lines.
pub fn save_recent(file: &Path, notes: &[RecentNote]) -> io::Result<()> {
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut out = String::new();
    for note in notes {
        let _ = writeln!(out, "{}\t{}", note.caret, encode_path(&note.path));
    }
    atomic_write(file, out.as_bytes())
}

/// Read the list in `file` without touching the notes: a missing file is empty, and a broken line is skipped.
pub fn load_recent(file: &Path) -> io::Result<RecentNotes> {
    let raw = match fs::read_to_string(file) {
        Ok(s) => s,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(RecentNotes::default()),
        Err(e) => return Err(e),
    };
    let mut list = RecentNotes::default();
    for line in raw.lines().rev() {
        if let Some((c, enc)) = line.split_once('\t')
            && let (Ok(caret), Some(path)) = (c.parse(), decode_path(enc))
        {
            list.opened(&path, caret);
        }
    }
    Ok(list)
}

#[cfg(test)]
#[path = "recent_tests.rs"]
mod tests;
