//! Pure synchronous per-note sync state machine with one serialized I/O slot and monotonic op IDs.
mod types;

pub use types::{DiskState, Effect, Input, IoOutcome, IoSlot, Phase, SaveError, SaveMode};

use crate::io::ContentHash;
use std::sync::Arc;

/// Pure per-note synchronization state machine.
#[derive(Clone, Debug)]
pub struct NoteState {
    epoch: u64,
    op_seq: u64,
    base: DiskState,
    live_rev: u64,
    saved_rev: u64,
    leased: bool,
    phase: Phase,
    io: IoSlot,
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

    /// Re-initialize on reopen while keeping `op_seq` and `leased` so stale completions stay rejected.
    pub fn reset(&mut self, base: DiskState, rev: u64) {
        self.epoch += 1;
        self.base = base;
        self.live_rev = rev;
        self.saved_rev = rev;
        self.phase = Phase::Synced;
        self.io = IoSlot::Idle;
        self.pending_save = None;
        self.disk_recheck = false;
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }
    pub fn base(&self) -> &DiskState {
        &self.base
    }
    pub fn phase(&self) -> &Phase {
        &self.phase
    }
    pub fn io_slot(&self) -> IoSlot {
        self.io
    }
    pub fn live_rev(&self) -> u64 {
        self.live_rev
    }
    pub fn saved_rev(&self) -> u64 {
        self.saved_rev
    }
    pub fn is_leased(&self) -> bool {
        self.leased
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
            Input::Edited { rev } => self.on_edited(rev, &mut out),
            Input::DebounceFired => self.on_debounce(&mut out),
            Input::Flush { rev, force } => self.on_flush(rev, force, &mut out),
            Input::DiskChanged => self.on_disk_changed(&mut out),
            Input::ReloadRequested => self.on_reload_requested(&mut out),
            Input::LeaseChanged { leased } => self.on_lease_changed(leased, &mut out),
            Input::IoDone { op_id, outcome } => self.on_io_done(op_id, outcome, &mut out),
        }
        out
    }

    fn next_op(&mut self) -> u64 {
        self.op_seq += 1;
        self.op_seq
    }

    fn set_phase(&mut self, next: Phase, out: &mut Vec<Effect>) {
        if self.phase != next {
            self.phase = next;
            out.push(Effect::NotifyPhase);
        }
    }

    fn launch_write(&mut self, mode: SaveMode, out: &mut Vec<Effect>) {
        let op_id = self.next_op();
        self.io = IoSlot::Writing {
            op_id,
            rev: self.live_rev,
            mode,
        };
        out.push(Effect::StartWrite {
            op_id,
            expected_base: self.base.hash(),
            mode,
        });
    }

    fn launch_read(&mut self, user_reload: bool, out: &mut Vec<Effect>) {
        let op_id = self.next_op();
        self.io = IoSlot::Reading { op_id, user_reload };
        out.push(Effect::StartRead { op_id });
    }

    fn enter_conflict(&mut self, disk: DiskState, include_forced: bool, out: &mut Vec<Effect>) {
        self.pending_save = None;
        out.push(Effect::CancelDebounce);
        self.set_phase(Phase::Conflict(disk), out);
        out.push(Effect::FailWaiters {
            err: SaveError::Conflict,
            include_forced,
        });
    }

    fn drain_follow_up(&mut self, out: &mut Vec<Effect>) {
        debug_assert_eq!(self.io, IoSlot::Idle);
        if let Some(mode) = self.pending_save.take() {
            if mode == SaveMode::Normal && matches!(self.phase, Phase::Conflict(_)) {
                out.push(Effect::FailWaiters {
                    err: SaveError::Conflict,
                    include_forced: false,
                });
            } else {
                self.launch_write(mode, out);
            }
        } else if self.disk_recheck && !self.leased {
            self.disk_recheck = false;
            self.launch_read(false, out);
        }
    }

    fn on_edited(&mut self, rev: u64, out: &mut Vec<Effect>) {
        self.live_rev = self.live_rev.max(rev);
        if let IoSlot::Reading { user_reload, .. } = &mut self.io {
            *user_reload = false;
        }
        if matches!(self.phase, Phase::Conflict(_)) {
            return;
        }
        let was_error = matches!(self.phase, Phase::Error(_));
        self.phase = Phase::Dirty;
        out.push(Effect::ArmDebounce);
        if was_error {
            out.push(Effect::NotifyPhase);
        }
    }

    fn on_debounce(&mut self, out: &mut Vec<Effect>) {
        if self.phase != Phase::Dirty || self.live_rev <= self.saved_rev {
            return;
        }
        match self.io {
            IoSlot::Idle => self.launch_write(SaveMode::Normal, out),
            IoSlot::Writing { rev, .. } if rev >= self.live_rev => {}
            IoSlot::Writing { .. } | IoSlot::Reading { .. } => {
                self.pending_save = Some(SaveMode::merge(self.pending_save, SaveMode::Normal));
            }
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
            out.push(Effect::FailWaiters {
                err: SaveError::Conflict,
                include_forced: false,
            });
            return;
        }
        if !force && self.is_clean() {
            out.push(Effect::ResolveWaiters {
                up_to_rev: self.saved_rev,
            });
            return;
        }
        out.push(Effect::CancelDebounce);
        match self.io {
            IoSlot::Idle => {
                self.pending_save = None;
                self.launch_write(mode, out);
            }
            IoSlot::Writing {
                rev: f_rev,
                mode: f_mode,
                ..
            } if self.live_rev <= f_rev && (!force || f_mode == SaveMode::Force) => {}
            IoSlot::Writing { .. } | IoSlot::Reading { .. } => {
                self.pending_save = Some(SaveMode::merge(self.pending_save, mode));
            }
        }
    }

    fn on_disk_changed(&mut self, out: &mut Vec<Effect>) {
        if self.io != IoSlot::Idle || self.leased {
            self.disk_recheck = true;
            return;
        }
        self.disk_recheck = false;
        self.launch_read(false, out);
    }

    fn on_reload_requested(&mut self, out: &mut Vec<Effect>) {
        let blocked = self.leased
            || matches!(
                self.io,
                IoSlot::Writing { .. }
                    | IoSlot::Reading {
                        user_reload: true,
                        ..
                    }
            );
        if blocked {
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
        self.launch_read(true, out);
    }

    fn on_lease_changed(&mut self, leased: bool, out: &mut Vec<Effect>) {
        let was_leased = self.leased;
        self.leased = leased;
        if was_leased && !leased && self.disk_recheck && self.io == IoSlot::Idle {
            self.disk_recheck = false;
            self.launch_read(false, out);
        }
    }

    fn on_io_done(&mut self, op_id: u64, outcome: IoOutcome, out: &mut Vec<Effect>) {
        if !self.io.matches(op_id) {
            return;
        }
        let slot = std::mem::replace(&mut self.io, IoSlot::Idle);
        match (slot, outcome) {
            (IoSlot::Writing { .. }, IoOutcome::WriteOk { rev, hash, text }) => {
                self.on_write_ok(rev, hash, text, out);
            }
            (IoSlot::Writing { .. }, IoOutcome::WriteConflict(disk)) => {
                self.on_write_failed(SaveError::Conflict, Phase::Conflict(disk), true, out);
            }
            (IoSlot::Writing { .. }, IoOutcome::WriteError(msg)) => {
                self.on_write_failed(SaveError::Io(msg.clone()), Phase::Error(msg), false, out);
            }
            (IoSlot::Reading { user_reload, .. }, IoOutcome::ReadOk(disk)) => {
                self.on_read_ok(user_reload, disk, out);
            }
            (IoSlot::Reading { .. }, IoOutcome::ReadError(msg)) => {
                self.set_phase(Phase::Error(msg), out);
                self.drain_follow_up(out);
            }
            (_, IoOutcome::Aborted) => {
                self.pending_save = None;
                out.push(Effect::ResolveWaiters {
                    up_to_rev: self.live_rev,
                });
            }
            _ => self.drain_follow_up(out),
        }
    }

    fn on_write_ok(&mut self, rev: u64, hash: ContentHash, text: Arc<str>, out: &mut Vec<Effect>) {
        self.base = DiskState::Present {
            text: Arc::clone(&text),
            hash,
        };
        self.saved_rev = self.saved_rev.max(rev);
        self.live_rev = self.live_rev.max(rev);
        out.push(Effect::UpdateIndex { rev, text });
        out.push(Effect::ResolveWaiters {
            up_to_rev: self.saved_rev,
        });
        let next = if self.live_rev == self.saved_rev {
            Phase::Synced
        } else {
            Phase::Dirty
        };
        self.set_phase(next, out);
        if self.phase == Phase::Dirty && self.pending_save.is_none() {
            out.push(Effect::ArmDebounce);
        }
        self.drain_follow_up(out);
    }

    fn on_write_failed(
        &mut self,
        err: SaveError,
        phase: Phase,
        is_conflict: bool,
        out: &mut Vec<Effect>,
    ) {
        if is_conflict {
            out.push(Effect::CancelDebounce);
        }
        if self.pending_save == Some(SaveMode::Force) {
            self.pending_save = None;
            out.push(Effect::FailWaiters {
                err,
                include_forced: false,
            });
            self.launch_write(SaveMode::Force, out);
            return;
        }
        self.pending_save = None;
        if is_conflict {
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
            self.drain_follow_up(out);
            return;
        }
        let DiskState::Present { text, hash } = disk else {
            if !user_reload && self.pending_save == Some(SaveMode::Force) {
                self.drain_follow_up(out);
            } else {
                self.enter_conflict(DiskState::Missing, false, out);
            }
            return;
        };
        if user_reload
            || (self.live_rev == self.saved_rev && self.pending_save != Some(SaveMode::Force))
        {
            if self.leased {
                self.disk_recheck = true;
                return;
            }
            self.apply_reload(text, hash, out);
            self.drain_follow_up(out);
        } else if self.pending_save == Some(SaveMode::Force) {
            self.drain_follow_up(out);
        } else {
            self.enter_conflict(DiskState::Present { text, hash }, false, out);
        }
    }

    fn apply_reload(&mut self, text: Arc<str>, hash: ContentHash, out: &mut Vec<Effect>) {
        let prev_rev = self.live_rev;
        self.epoch += 1;
        self.base = DiskState::Present {
            text: Arc::clone(&text),
            hash,
        };
        self.live_rev = 0;
        self.saved_rev = 0;
        self.pending_save = None;
        out.push(Effect::CancelDebounce);
        out.push(Effect::ApplyReload {
            text,
            hash,
            epoch: self.epoch,
        });
        out.push(Effect::ResolveWaiters {
            up_to_rev: prev_rev,
        });
        self.set_phase(Phase::Synced, out);
    }
}
