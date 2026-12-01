//! Pure data types for [`super::NoteState`] inputs, outcomes, phases, and side effects.
use crate::io::ContentHash;
use std::fmt;
use std::sync::Arc;

/// Snapshot of a note's state on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiskState {
    Present { text: Arc<str>, hash: ContentHash },
    Missing,
}

impl DiskState {
    pub fn hash(&self) -> Option<ContentHash> {
        match self {
            Self::Present { hash, .. } => Some(*hash),
            Self::Missing => None,
        }
    }

    pub fn text(&self) -> Option<&Arc<str>> {
        match self {
            Self::Present { text, .. } => Some(text),
            Self::Missing => None,
        }
    }
}

/// Write mode: normal hash-checked save or forced overwrite ("Keep mine").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveMode {
    Normal,
    Force,
}

impl SaveMode {
    pub(super) fn merge(existing: Option<Self>, incoming: Self) -> Self {
        match (existing, incoming) {
            (Some(Self::Force), _) | (_, Self::Force) => Self::Force,
            _ => Self::Normal,
        }
    }
}

/// High-level synchronization phase of an open note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    Synced,
    Dirty,
    Conflict(DiskState),
    Error(String),
}

/// Why a save failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveError {
    Conflict,
    Io(String),
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Conflict => write!(f, "Not saved: file changed on disk"),
            Self::Io(e) => write!(f, "Not saved: {e}"),
        }
    }
}

/// Active disk operation slot; at most one read or write runs at a time per note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IoSlot {
    Idle,
    Writing {
        op_id: u64,
        rev: u64,
        mode: SaveMode,
    },
    Reading {
        op_id: u64,
        user_reload: bool,
    },
}

impl IoSlot {
    pub(super) fn matches(self, id: u64) -> bool {
        matches!(self, Self::Writing { op_id, .. } | Self::Reading { op_id, .. } if op_id == id)
    }
}

/// Events fed into [`super::NoteState::apply`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    Edited { rev: u64 },
    DebounceFired,
    Flush { rev: u64, force: bool },
    DiskChanged,
    ReloadRequested,
    LeaseChanged { leased: bool },
    IoDone { op_id: u64, outcome: IoOutcome },
}

/// Result returned from a disk read or write operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IoOutcome {
    WriteOk {
        rev: u64,
        hash: ContentHash,
        text: Arc<str>,
    },
    WriteConflict(DiskState),
    WriteError(String),
    ReadOk(DiskState),
    ReadError(String),
    Aborted,
}

/// Side effects requested by [`super::NoteState::apply`] and executed by the store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    ArmDebounce,
    CancelDebounce,
    StartWrite {
        op_id: u64,
        expected_base: Option<ContentHash>,
        mode: SaveMode,
    },
    StartRead {
        op_id: u64,
    },
    ApplyReload {
        text: Arc<str>,
        hash: ContentHash,
        epoch: u64,
    },
    UpdateIndex {
        rev: u64,
        text: Arc<str>,
    },
    ResolveWaiters {
        up_to_rev: u64,
    },
    FailWaiters {
        err: SaveError,
        include_forced: bool,
    },
    NotifyPhase,
}
