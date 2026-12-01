//! Per-document state, RAII leases, and public store status/event types.
use crate::io::ContentHash;
use crate::path::CanonicalPath;
use gpui::{App, EntityId, Task};
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Live buffer snapshot callback owned by [`super::DocumentStore`]; returns `None` once the view is dropped.
pub type NoteReader = Box<dyn Fn(&App) -> Option<(u64, String)>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveStatus {
    Clean,
    Dirty,
    Saving,
    Conflict,
    Error(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveError {
    Conflict,
    Io(String),
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SaveError::Conflict => write!(f, "Not saved: file changed on disk"),
            SaveError::Io(e) => write!(f, "Not saved: {e}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LeaveError {
    Leased,
    Save(SaveError),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreEvent {
    Saved {
        path: CanonicalPath,
        rev: u64,
    },
    Conflict {
        path: CanonicalPath,
    },
    Error {
        path: CanonicalPath,
        message: String,
    },
}

/// RAII guard preventing a note from being replaced or reloaded while a draft is open.
pub struct Lease(pub(super) Arc<AtomicUsize>);

impl Drop for Lease {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Release);
    }
}

pub(super) type Waiter = (u64, bool, async_channel::Sender<Result<(), SaveError>>);

pub(super) struct OpenDoc {
    pub(super) owner: Option<EntityId>,
    pub(super) reader: Option<NoteReader>,
    pub(super) base_hash: Option<ContentHash>,
    pub(super) rev: u64,
    pub(super) saved_rev: u64,
    pub(super) status: SaveStatus,
    pub(super) leases: Arc<AtomicUsize>,
    pub(super) in_flight: Option<u64>,
    pub(super) pending_write: Option<(u64, String, bool)>,
    pub(super) debounce: Option<Task<()>>,
    pub(super) write_task: Option<Task<()>>,
    pub(super) waiters: Vec<Waiter>,
}

impl OpenDoc {
    pub(super) fn new(
        owner: Option<EntityId>,
        reader: NoteReader,
        base_hash: Option<ContentHash>,
        rev: u64,
    ) -> Self {
        Self {
            owner,
            reader: Some(reader),
            base_hash,
            rev,
            saved_rev: rev,
            status: SaveStatus::Clean,
            leases: Arc::new(AtomicUsize::new(0)),
            in_flight: None,
            pending_write: None,
            debounce: None,
            write_task: None,
            waiters: Vec::new(),
        }
    }

    pub(super) fn is_leased(&self) -> bool {
        self.leases.load(Ordering::Acquire) > 0
    }

    pub(super) fn live_snapshot(&self, cx: &App) -> Option<(u64, String)> {
        self.reader.as_ref().and_then(|r| r(cx))
    }

    pub(super) fn is_alive(&self, cx: &App) -> bool {
        self.live_snapshot(cx).is_some()
    }

    pub(super) fn is_clean(&self, cx: &App) -> bool {
        let live_rev = self
            .live_snapshot(cx)
            .map_or(self.rev, |(r, _)| r.max(self.rev));
        live_rev == self.saved_rev && self.in_flight.is_none() && self.pending_write.is_none()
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
