//! Document save status, error types, store events, flush items, and RAII document leases.
use crate::path::CanonicalPath;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Save state of an open document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveStatus {
    Clean,
    Dirty,
    Saving,
    Conflict,
    Error(String),
}

/// Why a save did not complete.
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

/// Snapshot of one open note to flush during multi-window quit.
#[derive(Clone, Debug)]
pub struct FlushItem {
    pub path: CanonicalPath,
    pub rev: u64,
    pub text: String,
}

/// Why leaving a note was blocked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LeaveError {
    /// An open overlay holds a lease on this document.
    Leased,
    /// Saving dirty changes before leaving failed.
    Save(SaveError),
}

/// Events emitted by [`crate::DocumentStore`] when background writes finish.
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
pub struct Lease {
    count: Arc<AtomicUsize>,
}

impl Lease {
    pub(crate) fn acquire(count: &Arc<AtomicUsize>) -> Self {
        count.fetch_add(1, Ordering::AcqRel);
        Self {
            count: Arc::clone(count),
        }
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        self.count.fetch_sub(1, Ordering::Release);
    }
}
