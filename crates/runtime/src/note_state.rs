//! Pure synchronous per-note sync state machine with one serialized I/O slot and monotonic op IDs.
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
}

/// Write mode: normal hash-checked save or forced overwrite ("Keep mine").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveMode {
    Normal,
    Force,
}

/// High-level synchronization phase of an open note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    Synced,
    Dirty,
    Conflict(DiskState),
    Error(String),
}

/// Why a save or leave operation failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveError {
    Leased,
    Conflict,
    Io(String),
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Leased => write!(f, "close open overlay first"),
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

/// Events fed into [`NoteState::apply`].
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

/// Side effects requested by [`NoteState::apply`] and executed by the store.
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

/// Pure per-note synchronization state machine.
#[derive(Clone, Debug)]
pub struct NoteState {
    pub epoch: u64,
    op_seq: u64,
    pub base: DiskState,
    pub live_rev: u64,
    pub saved_rev: u64,
    pub leased: bool,
    pub phase: Phase,
    pub io: IoSlot,
    pending_save: Option<SaveMode>,
    disk_recheck: bool,
}

impl NoteState {
    pub fn new(base: DiskState, rev: u64) -> Self {
        Self {
            epoch: 0,
            op_seq: 0,
            base,
            live_rev: rev,
            saved_rev: rev,
            leased: false,
            phase: Phase::Synced,
            io: IoSlot::Idle,
            pending_save: None,
            disk_recheck: false,
        }
    }

    /// Re-initialize on reopen while keeping `op_seq` so stale completions stay rejected.
    pub fn reset(&mut self, base: DiskState, rev: u64) {
        self.epoch += 1;
        (self.base, self.live_rev, self.saved_rev, self.leased) = (base, rev, rev, false);
        (self.phase, self.io, self.pending_save, self.disk_recheck) =
            (Phase::Synced, IoSlot::Idle, None, false);
    }

    /// Clear any in-flight read after this note's file moved to a new path, bumping `op_seq`
    /// so stale completions for the old path are ignored.
    pub fn rebound(&mut self) {
        self.op_seq += 1;
        if matches!(self.io, IoSlot::Reading { .. }) {
            self.io = IoSlot::Idle;
        }
        self.disk_recheck = false;
    }

    pub fn is_saving(&self) -> bool {
        matches!(self.io, IoSlot::Writing { .. }) || self.pending_save.is_some()
    }

    pub fn is_clean(&self) -> bool {
        self.live_rev == self.saved_rev
            && self.phase == Phase::Synced
            && self.io == IoSlot::Idle
            && self.pending_save.is_none()
    }

    /// Advance the state machine by one `input` and return the effects to execute.
    pub fn apply(&mut self, input: Input) -> Vec<Effect> {
        let mut out = Vec::new();
        match input {
            Input::Edited { rev } => {
                self.live_rev = self.live_rev.max(rev);
                if let IoSlot::Reading { user_reload, .. } = &mut self.io {
                    *user_reload = false;
                }
                if !matches!(self.phase, Phase::Conflict(_)) {
                    let was_err = matches!(self.phase, Phase::Error(_));
                    self.phase = Phase::Dirty;
                    out.push(Effect::ArmDebounce);
                    if was_err {
                        out.push(Effect::NotifyPhase);
                    }
                }
            }
            Input::DebounceFired
                if self.phase == Phase::Dirty && self.live_rev > self.saved_rev =>
            {
                match self.io {
                    IoSlot::Idle => self.start_write(SaveMode::Normal, &mut out),
                    IoSlot::Writing { rev, .. } if rev >= self.live_rev => {}
                    _ => self.queue_save(SaveMode::Normal),
                }
            }
            Input::DebounceFired => {}
            Input::Flush { rev, force } => self.on_flush(rev, force, &mut out),
            Input::DiskChanged if self.io != IoSlot::Idle || self.leased => {
                self.disk_recheck = true
            }
            Input::DiskChanged => {
                self.disk_recheck = false;
                self.start_read(false, &mut out);
            }
            Input::ReloadRequested => self.on_reload(&mut out),
            Input::LeaseChanged { leased } => {
                if std::mem::replace(&mut self.leased, leased)
                    && !leased
                    && self.disk_recheck
                    && self.io == IoSlot::Idle
                {
                    self.disk_recheck = false;
                    self.start_read(false, &mut out);
                }
            }
            Input::IoDone { op_id, outcome } => self.on_io_done(op_id, outcome, &mut out),
        }
        out
    }

    fn queue_save(&mut self, mode: SaveMode) {
        self.pending_save = Some(match (self.pending_save, mode) {
            (Some(SaveMode::Force), _) | (_, SaveMode::Force) => SaveMode::Force,
            _ => SaveMode::Normal,
        });
    }

    fn set_phase(&mut self, next: Phase, out: &mut Vec<Effect>) {
        if self.phase != next {
            self.phase = next;
            out.push(Effect::NotifyPhase);
        }
    }

    fn start_write(&mut self, mode: SaveMode, out: &mut Vec<Effect>) {
        self.op_seq += 1;
        self.io = IoSlot::Writing {
            op_id: self.op_seq,
            rev: self.live_rev,
            mode,
        };
        out.push(Effect::StartWrite {
            op_id: self.op_seq,
            expected_base: self.base.hash(),
            mode,
        });
    }

    fn start_read(&mut self, user_reload: bool, out: &mut Vec<Effect>) {
        self.op_seq += 1;
        self.io = IoSlot::Reading {
            op_id: self.op_seq,
            user_reload,
        };
        out.push(Effect::StartRead { op_id: self.op_seq });
    }

    fn drain(&mut self, out: &mut Vec<Effect>) {
        if let Some(mode) = self.pending_save.take() {
            if mode == SaveMode::Normal && matches!(self.phase, Phase::Conflict(_)) {
                out.push(Effect::FailWaiters {
                    err: SaveError::Conflict,
                    include_forced: false,
                });
            } else {
                self.start_write(mode, out);
            }
        } else if self.disk_recheck && !self.leased {
            self.disk_recheck = false;
            self.start_read(false, out);
        }
    }

    fn on_flush(&mut self, rev: u64, force: bool, out: &mut Vec<Effect>) {
        self.live_rev = self.live_rev.max(rev);
        let mode = if force {
            SaveMode::Force
        } else {
            SaveMode::Normal
        };
        let forcing = matches!(
            self.io,
            IoSlot::Writing {
                mode: SaveMode::Force,
                ..
            }
        ) || self.pending_save == Some(SaveMode::Force);
        if !force && matches!(self.phase, Phase::Conflict(_)) && !forcing {
            return out.push(Effect::FailWaiters {
                err: SaveError::Conflict,
                include_forced: false,
            });
        }
        if !force && self.is_clean() {
            return out.push(Effect::ResolveWaiters {
                up_to_rev: self.saved_rev,
            });
        }
        out.push(Effect::CancelDebounce);
        match self.io {
            IoSlot::Idle => {
                self.pending_save = None;
                self.start_write(mode, out);
            }
            IoSlot::Writing {
                rev: r, mode: m, ..
            } if self.live_rev <= r && (!force || m == SaveMode::Force) => {}
            _ => self.queue_save(mode),
        }
    }

    fn on_reload(&mut self, out: &mut Vec<Effect>) {
        if self.leased
            || matches!(
                self.io,
                IoSlot::Writing { .. }
                    | IoSlot::Reading {
                        user_reload: true,
                        ..
                    }
            )
        {
            return;
        }
        self.disk_recheck = false;
        if self.pending_save.take().is_some() {
            out.push(Effect::FailWaiters {
                err: SaveError::Conflict,
                include_forced: true,
            });
        }
        out.push(Effect::CancelDebounce);
        self.start_read(true, out);
    }

    fn on_io_done(&mut self, op_id: u64, outcome: IoOutcome, out: &mut Vec<Effect>) {
        let active = matches!(self.io, IoSlot::Writing { op_id: id, .. } | IoSlot::Reading { op_id: id, .. } if id == op_id);
        if !active {
            return;
        }
        match (std::mem::replace(&mut self.io, IoSlot::Idle), outcome) {
            (IoSlot::Writing { .. }, IoOutcome::WriteOk { rev, hash, text }) => {
                self.base = DiskState::Present {
                    text: Arc::clone(&text),
                    hash,
                };
                (self.saved_rev, self.live_rev) = (self.saved_rev.max(rev), self.live_rev.max(rev));
                out.extend([
                    Effect::UpdateIndex { rev, text },
                    Effect::ResolveWaiters {
                        up_to_rev: self.saved_rev,
                    },
                ]);
                self.sync_clean_phase(out);
                self.drain(out);
            }
            (IoSlot::Writing { .. }, IoOutcome::WriteConflict(d)) => {
                self.on_write_fail(SaveError::Conflict, Phase::Conflict(d), true, out);
            }
            (IoSlot::Writing { .. }, IoOutcome::WriteError(m)) => {
                self.on_write_fail(SaveError::Io(m.clone()), Phase::Error(m), false, out);
            }
            (IoSlot::Reading { user_reload, .. }, IoOutcome::ReadOk(disk)) => {
                self.on_read_ok(user_reload, disk, out);
            }
            (IoSlot::Reading { .. }, IoOutcome::ReadError(m)) => {
                self.set_phase(Phase::Error(m), out);
                self.drain(out);
            }
            (_, IoOutcome::Aborted) => {
                self.pending_save = None;
                out.push(Effect::ResolveWaiters {
                    up_to_rev: self.live_rev,
                });
            }
            _ => self.drain(out),
        }
    }

    fn sync_clean_phase(&mut self, out: &mut Vec<Effect>) {
        let next = if self.live_rev > self.saved_rev {
            Phase::Dirty
        } else {
            Phase::Synced
        };
        self.set_phase(next, out);
        if self.phase == Phase::Dirty && self.pending_save.is_none() {
            out.push(Effect::ArmDebounce);
        }
    }

    fn on_write_fail(
        &mut self,
        err: SaveError,
        phase: Phase,
        conflict: bool,
        out: &mut Vec<Effect>,
    ) {
        if conflict {
            out.push(Effect::CancelDebounce);
        }
        if self.pending_save == Some(SaveMode::Force) {
            self.pending_save = None;
            out.push(Effect::FailWaiters {
                err,
                include_forced: false,
            });
            return self.start_write(SaveMode::Force, out);
        }
        self.pending_save = None;
        if conflict {
            self.disk_recheck = false;
        }
        self.set_phase(phase, out);
        out.push(Effect::FailWaiters {
            err,
            include_forced: true,
        });
    }

    fn on_read_ok(&mut self, user_reload: bool, disk: DiskState, out: &mut Vec<Effect>) {
        if !user_reload && disk.hash() == self.base.hash() {
            if matches!(self.phase, Phase::Conflict(_) | Phase::Error(_)) {
                self.sync_clean_phase(out);
            }
            return self.drain(out);
        }
        let forcing = self.pending_save == Some(SaveMode::Force);
        let DiskState::Present { text, hash } = disk else {
            return if !user_reload && forcing {
                self.drain(out)
            } else {
                self.enter_conflict(DiskState::Missing, out)
            };
        };
        if user_reload || (self.live_rev == self.saved_rev && !forcing) {
            if self.leased {
                self.disk_recheck = true;
                return;
            }
            let prev = self.live_rev;
            self.epoch += 1;
            self.base = DiskState::Present {
                text: Arc::clone(&text),
                hash,
            };
            (self.live_rev, self.saved_rev, self.pending_save) = (0, 0, None);
            out.extend([
                Effect::CancelDebounce,
                Effect::ApplyReload {
                    text,
                    hash,
                    epoch: self.epoch,
                },
                Effect::ResolveWaiters { up_to_rev: prev },
            ]);
            self.set_phase(Phase::Synced, out);
            self.drain(out);
        } else if forcing {
            self.drain(out);
        } else {
            self.enter_conflict(DiskState::Present { text, hash }, out);
        }
    }

    fn enter_conflict(&mut self, disk: DiskState, out: &mut Vec<Effect>) {
        self.pending_save = None;
        out.push(Effect::CancelDebounce);
        self.set_phase(Phase::Conflict(disk), out);
        out.push(Effect::FailWaiters {
            err: SaveError::Conflict,
            include_forced: false,
        });
    }
}
