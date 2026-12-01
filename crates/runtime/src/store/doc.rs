//! Per-document runtime entry, live buffer reader, RAII lease, and store event types.
use crate::io::{ContentHash, WriteCheck, atomic_write, compare_and_write, hash_bytes, read_note};
use crate::note_state::{DiskState, IoOutcome, NoteState, Phase, SaveError, SaveMode};
use crate::path::CanonicalPath;
use gpui::{App, EntityId, Task};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Live buffer callbacks owned by [`super::DocumentStore`]; return `None` once the view is dropped.
pub struct NoteReader {
    rev: Box<dyn Fn(&App) -> Option<u64>>,
    snapshot: Box<dyn Fn(&App) -> Option<(u64, String)>>,
}

impl NoteReader {
    pub fn new(
        rev: impl Fn(&App) -> Option<u64> + 'static,
        snapshot: impl Fn(&App) -> Option<(u64, String)> + 'static,
    ) -> Self {
        Self {
            rev: Box::new(rev),
            snapshot: Box::new(snapshot),
        }
    }

    pub fn rev(&self, cx: &App) -> Option<u64> {
        (self.rev)(cx)
    }

    pub fn snapshot(&self, cx: &App) -> Option<(u64, String)> {
        (self.snapshot)(cx)
    }
}

/// Why leaving or replacing an open note failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LeaveError {
    Leased,
    Save(SaveError),
}

/// Events emitted by [`super::DocumentStore`] to open windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreEvent {
    Saved {
        path: CanonicalPath,
        rev: u64,
        text: Arc<str>,
    },
    Reload {
        path: CanonicalPath,
        text: Arc<str>,
        hash: ContentHash,
        epoch: u64,
    },
    PhaseChanged {
        path: CanonicalPath,
        phase: Phase,
    },
}

/// RAII guard preventing a note from being replaced or reloaded while a draft is open.
pub struct Lease {
    pub(super) path: CanonicalPath,
    pub(super) count: Arc<AtomicUsize>,
    pub(super) on_release: async_channel::Sender<CanonicalPath>,
}

impl Drop for Lease {
    fn drop(&mut self) {
        if self.count.fetch_sub(1, Ordering::AcqRel) == 1 {
            let _ = self.on_release.try_send(self.path.clone());
        }
    }
}

pub(super) type Waiter = (u64, bool, async_channel::Sender<Result<(), SaveError>>);

pub(super) struct OpenDoc {
    pub(super) owner: Option<EntityId>,
    pub(super) reader: Option<NoteReader>,
    pub(super) state: NoteState,
    pub(super) leases: Arc<AtomicUsize>,
    pub(super) debounce: Option<Task<()>>,
    pub(super) io_task: Option<Task<()>>,
    pub(super) waiters: Vec<Waiter>,
}

impl OpenDoc {
    pub(super) fn new(
        owner: Option<EntityId>,
        reader: NoteReader,
        base: DiskState,
        rev: u64,
    ) -> Self {
        Self {
            owner,
            reader: Some(reader),
            state: NoteState::new(base, rev),
            leases: Arc::new(AtomicUsize::new(0)),
            debounce: None,
            io_task: None,
            waiters: Vec::new(),
        }
    }

    pub(super) fn is_leased(&self) -> bool {
        self.leases.load(Ordering::Acquire) > 0
    }

    pub(super) fn live_rev(&self, cx: &App) -> Option<u64> {
        self.reader.as_ref().and_then(|r| r.rev(cx))
    }

    pub(super) fn live_snapshot(&self, cx: &App) -> Option<(u64, String)> {
        self.reader.as_ref().and_then(|r| r.snapshot(cx))
    }

    pub(super) fn is_alive(&self, cx: &App) -> bool {
        self.live_rev(cx).is_some()
    }

    pub(super) fn is_clean(&self, cx: &App) -> bool {
        let rev = self
            .live_rev(cx)
            .map_or(self.state.live_rev(), |r| r.max(self.state.live_rev()));
        self.state.is_clean() && rev == self.state.saved_rev()
    }

    pub(super) fn notify_waiters_up_to(&mut self, rev: u64) {
        self.waiters.retain(|(target, _, tx)| {
            if *target <= rev {
                let _ = tx.try_send(Ok(()));
                false
            } else {
                true
            }
        });
    }

    pub(super) fn fail_waiters(&mut self, err: &SaveError, include_forced: bool) {
        self.waiters.retain(|(_, forced, tx)| {
            if include_forced || !*forced {
                let _ = tx.try_send(Err(err.clone()));
                false
            } else {
                true
            }
        });
    }
}

pub(super) enum FlushStep {
    Done(u64),
    Wait(u64, async_channel::Receiver<Result<(), SaveError>>),
}

pub(super) fn run_write(
    path: &CanonicalPath,
    expected_base: Option<ContentHash>,
    mode: SaveMode,
    rev: u64,
    text: String,
) -> IoOutcome {
    let res = match mode {
        SaveMode::Force => atomic_write(path.as_path(), text.as_bytes())
            .map(|()| WriteCheck::Written(hash_bytes(text.as_bytes()))),
        SaveMode::Normal => compare_and_write(path, expected_base, &text),
    };
    match res {
        Ok(WriteCheck::Written(hash)) => IoOutcome::WriteOk {
            rev,
            hash,
            text: Arc::from(text),
        },
        Ok(WriteCheck::Conflict {
            disk_text,
            disk_hash,
        }) => {
            let disk = match (disk_text, disk_hash) {
                (Some(t), Some(h)) => DiskState::Present {
                    text: Arc::from(t),
                    hash: h,
                },
                _ => DiskState::Missing,
            };
            IoOutcome::WriteConflict(disk)
        }
        Err(e) => IoOutcome::WriteError(e.to_string()),
    }
}

pub(super) fn run_read(path: &CanonicalPath) -> IoOutcome {
    match read_note(path) {
        Ok(Some((text, hash))) => IoOutcome::ReadOk(DiskState::Present {
            text: Arc::from(text),
            hash,
        }),
        Ok(None) => IoOutcome::ReadOk(DiskState::Missing),
        Err(e) => IoOutcome::ReadError(e.to_string()),
    }
}
