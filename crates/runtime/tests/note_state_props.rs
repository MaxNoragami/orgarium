//! Seeded property test checking `NoteState::apply` against an independent reference model.
use runtime::{
    ContentHash, DiskState, Effect, Input, IoOutcome, NoteState, Phase, SaveError, SaveMode,
    hash_bytes,
};
use std::sync::Arc;
use testkit::{Rng, cases};

fn disk(text: &str) -> DiskState {
    DiskState::Present {
        text: Arc::from(text),
        hash: hash_bytes(text.as_bytes()),
    }
}

fn hash(text: &str) -> ContentHash {
    hash_bytes(text.as_bytes())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RefOp {
    Write { id: u64, rev: u64, mode: SaveMode },
    Read { id: u64, user: bool },
}

impl RefOp {
    fn id(self) -> u64 {
        match self {
            Self::Write { id, .. } | Self::Read { id, .. } => id,
        }
    }
}

/// A plain model of a note's save state, written without `NoteState`'s code so
/// the two check each other.
struct RefNote {
    base: DiskState,
    live_rev: u64,
    saved_rev: u64,
    leased: bool,
    phase: Phase,
    active: Option<RefOp>,
    next_op: u64,
    want_write: Option<SaveMode>,
    want_recheck: bool,
}

impl RefNote {
    fn new(base: DiskState, rev: u64) -> Self {
        Self {
            base,
            live_rev: rev,
            saved_rev: rev,
            leased: false,
            phase: Phase::Synced,
            active: None,
            next_op: 0,
            want_write: None,
            want_recheck: false,
        }
    }

    fn clean(&self) -> bool {
        self.live_rev == self.saved_rev
            && self.phase == Phase::Synced
            && self.active.is_none()
            && self.want_write.is_none()
    }

    fn spawn_write(&mut self, mode: SaveMode) -> Effect {
        self.next_op += 1;
        let id = self.next_op;
        self.active = Some(RefOp::Write {
            id,
            rev: self.live_rev,
            mode,
        });
        Effect::StartWrite {
            op_id: id,
            expected_base: self.base.hash(),
            mode,
        }
    }

    fn spawn_read(&mut self, user: bool) -> Effect {
        self.next_op += 1;
        let id = self.next_op;
        self.active = Some(RefOp::Read { id, user });
        Effect::StartRead { op_id: id }
    }

    fn queue(&mut self, mode: SaveMode) {
        self.want_write = Some(match (self.want_write, mode) {
            (Some(SaveMode::Force), _) | (_, SaveMode::Force) => SaveMode::Force,
            _ => SaveMode::Normal,
        });
    }

    fn follow_up(&mut self) -> Option<Effect> {
        if let Some(m) = self.want_write.take() {
            if m == SaveMode::Normal && matches!(self.phase, Phase::Conflict(_)) {
                None
            } else {
                Some(self.spawn_write(m))
            }
        } else if self.want_recheck && !self.leased {
            self.want_recheck = false;
            Some(self.spawn_read(false))
        } else {
            None
        }
    }

    fn step_io(
        &mut self,
        op_id: u64,
        outcome: &IoOutcome,
        actual: &[Effect],
        ctx: &str,
    ) -> (Option<Effect>, bool) {
        if self.active.is_none_or(|op| op.id() != op_id) {
            assert!(actual.is_empty(), "{ctx}: stale op_id must be ignored");
            return (None, false);
        }
        let prev_base = self.base.clone();
        let prev_dirty = self.live_rev > self.saved_rev;
        let slot = self.active.take().unwrap();
        match (slot, outcome) {
            (RefOp::Write { .. }, IoOutcome::WriteOk { rev, hash, text }) => {
                self.base = DiskState::Present {
                    text: Arc::clone(text),
                    hash: *hash,
                };
                self.saved_rev = self.saved_rev.max(*rev);
                self.live_rev = self.live_rev.max(*rev);
                self.phase = if self.live_rev == self.saved_rev {
                    Phase::Synced
                } else {
                    Phase::Dirty
                };
                (self.follow_up(), false)
            }
            (RefOp::Write { .. }, IoOutcome::WriteConflict(d)) => {
                if self.want_write == Some(SaveMode::Force) {
                    self.want_write = None;
                    (Some(self.spawn_write(SaveMode::Force)), false)
                } else {
                    self.want_write = None;
                    self.want_recheck = false;
                    self.phase = Phase::Conflict(d.clone());
                    (None, false)
                }
            }
            (RefOp::Write { .. }, IoOutcome::WriteError(m)) => {
                if self.want_write == Some(SaveMode::Force) {
                    self.want_write = None;
                    (Some(self.spawn_write(SaveMode::Force)), false)
                } else {
                    self.want_write = None;
                    self.phase = Phase::Error(m.clone());
                    (None, false)
                }
            }
            (RefOp::Read { user: false, .. }, IoOutcome::ReadOk(d))
                if d.hash() == prev_base.hash() =>
            {
                if matches!(self.phase, Phase::Conflict(_) | Phase::Error(_)) {
                    self.phase = if self.live_rev > self.saved_rev {
                        Phase::Dirty
                    } else {
                        Phase::Synced
                    };
                }
                (self.follow_up(), false)
            }
            (RefOp::Read { user, .. }, IoOutcome::ReadOk(DiskState::Missing)) => {
                if !user && self.want_write == Some(SaveMode::Force) {
                    (self.follow_up(), false)
                } else {
                    self.want_write = None;
                    self.phase = Phase::Conflict(DiskState::Missing);
                    (None, false)
                }
            }
            (RefOp::Read { user, .. }, IoOutcome::ReadOk(DiskState::Present { text, hash })) => {
                if user || (!prev_dirty && self.want_write != Some(SaveMode::Force)) {
                    if self.leased {
                        self.want_recheck = true;
                        (None, false)
                    } else {
                        self.base = DiskState::Present {
                            text: Arc::clone(text),
                            hash: *hash,
                        };
                        self.live_rev = 0;
                        self.saved_rev = 0;
                        self.want_write = None;
                        self.phase = Phase::Synced;
                        (self.follow_up(), true)
                    }
                } else if self.want_write == Some(SaveMode::Force) {
                    (self.follow_up(), false)
                } else {
                    self.want_write = None;
                    self.phase = Phase::Conflict(DiskState::Present {
                        text: Arc::clone(text),
                        hash: *hash,
                    });
                    (None, false)
                }
            }
            (RefOp::Read { .. }, IoOutcome::ReadError(m)) => {
                self.phase = Phase::Error(m.clone());
                (self.follow_up(), false)
            }
            (_, IoOutcome::Aborted) => {
                self.want_write = None;
                (None, false)
            }
            _ => (self.follow_up(), false),
        }
    }

    fn step_and_check(&mut self, input: &Input, actual: &[Effect], state: &NoteState, ctx: &str) {
        let started: Vec<_> = actual
            .iter()
            .filter(|e| matches!(e, Effect::StartWrite { .. } | Effect::StartRead { .. }))
            .collect();
        assert!(
            started.len() <= 1,
            "{ctx}: multiple ops started: {actual:?}"
        );
        if self.leased {
            assert!(
                !actual
                    .iter()
                    .any(|e| matches!(e, Effect::ApplyReload { .. })),
                "{ctx}: reload while leased"
            );
        }

        let (mut expected_io, mut expected_reload) = (None, false);
        match input {
            Input::Edited { rev } => {
                self.live_rev = self.live_rev.max(*rev);
                if let Some(RefOp::Read { user, .. }) = &mut self.active {
                    *user = false;
                }
                if !matches!(self.phase, Phase::Conflict(_)) {
                    self.phase = Phase::Dirty;
                    assert!(
                        actual.contains(&Effect::ArmDebounce),
                        "{ctx}: missing ArmDebounce"
                    );
                } else {
                    assert!(actual.is_empty(), "{ctx}: edit in conflict must be quiet");
                }
            }
            Input::DebounceFired => {
                if self.phase == Phase::Dirty && self.live_rev > self.saved_rev {
                    match self.active {
                        None => expected_io = Some(self.spawn_write(SaveMode::Normal)),
                        Some(RefOp::Write { rev, .. }) if rev >= self.live_rev => {}
                        Some(_) => self.queue(SaveMode::Normal),
                    }
                }
            }
            Input::Flush { rev, force } => {
                self.live_rev = self.live_rev.max(*rev);
                let mode = if *force {
                    SaveMode::Force
                } else {
                    SaveMode::Normal
                };
                let forcing = matches!(
                    self.active,
                    Some(RefOp::Write {
                        mode: SaveMode::Force,
                        ..
                    })
                ) || self.want_write == Some(SaveMode::Force);
                if !force && matches!(self.phase, Phase::Conflict(_)) && !forcing {
                    assert!(
                        actual.contains(&Effect::FailWaiters {
                            err: SaveError::Conflict,
                            include_forced: false
                        }),
                        "{ctx}"
                    );
                } else if !force && self.clean() {
                    assert!(
                        actual.contains(&Effect::ResolveWaiters {
                            up_to_rev: self.saved_rev
                        }),
                        "{ctx}"
                    );
                } else {
                    match self.active {
                        None => {
                            self.want_write = None;
                            expected_io = Some(self.spawn_write(mode));
                        }
                        Some(RefOp::Write {
                            rev: f_rev,
                            mode: f_mode,
                            ..
                        }) if self.live_rev <= f_rev && (!force || f_mode == SaveMode::Force) => {}
                        Some(_) => self.queue(mode),
                    }
                }
            }
            Input::DiskChanged => {
                if self.active.is_some() || self.leased {
                    self.want_recheck = true;
                } else {
                    self.want_recheck = false;
                    expected_io = Some(self.spawn_read(false));
                }
            }
            Input::ReloadRequested => {
                let busy = self.leased
                    || matches!(
                        self.active,
                        Some(RefOp::Write { .. } | RefOp::Read { user: true, .. })
                    );
                if !busy {
                    self.want_recheck = false;
                    self.want_write = None;
                    expected_io = Some(self.spawn_read(true));
                }
            }
            Input::LeaseChanged { leased } => {
                let was = self.leased;
                self.leased = *leased;
                if was && !*leased && self.want_recheck && self.active.is_none() {
                    self.want_recheck = false;
                    expected_io = Some(self.spawn_read(false));
                }
            }
            Input::IoDone { op_id, outcome } => {
                (expected_io, expected_reload) = self.step_io(*op_id, outcome, actual, ctx);
            }
        }

        assert_eq!(state.phase, self.phase, "{ctx}: phase");
        assert_eq!(state.base, self.base, "{ctx}: base");
        assert_eq!(state.live_rev, self.live_rev, "{ctx}: live_rev");
        assert_eq!(state.saved_rev, self.saved_rev, "{ctx}: saved_rev");
        assert_eq!(state.leased, self.leased, "{ctx}: leased");
        assert_eq!(state.is_clean(), self.clean(), "{ctx}: clean");
        assert_eq!(started.first().copied().cloned(), expected_io, "{ctx}: io");
        assert_eq!(
            actual
                .iter()
                .any(|e| matches!(e, Effect::ApplyReload { .. })),
            expected_reload,
            "{ctx}: reload"
        );
    }
}

fn random_input(rng: &mut Rng, next_rev: &mut u64, ops: &[(u64, bool)]) -> Input {
    const BODIES: [&str; 5] = ["v0", "v1", "v2", "ext", "other"];
    match rng.below(10) {
        0..=1 => {
            *next_rev += 1;
            Input::Edited { rev: *next_rev }
        }
        2 => Input::DebounceFired,
        3 => Input::Flush {
            rev: *next_rev,
            force: rng.one_in(3),
        },
        4 => Input::DiskChanged,
        5 => Input::ReloadRequested,
        6 => Input::LeaseChanged {
            leased: rng.one_in(2),
        },
        _ => {
            let (op_id, is_write) = if !ops.is_empty() && !rng.one_in(6) {
                if rng.one_in(2) {
                    *ops.last().unwrap()
                } else {
                    ops[rng.below(ops.len())]
                }
            } else {
                (rng.below(10) as u64, rng.one_in(2))
            };
            let pick_disk = |r: &mut Rng| {
                if r.one_in(4) {
                    DiskState::Missing
                } else {
                    disk(r.pick(&BODIES))
                }
            };
            let outcome = if is_write {
                match rng.below(5) {
                    0..=2 => {
                        let t = rng.pick(&BODIES);
                        IoOutcome::WriteOk {
                            rev: *next_rev,
                            hash: hash(t),
                            text: Arc::from(t),
                        }
                    }
                    3 => IoOutcome::WriteConflict(pick_disk(rng)),
                    _ => IoOutcome::WriteError("disk full".into()),
                }
            } else {
                match rng.below(5) {
                    0..=3 => IoOutcome::ReadOk(pick_disk(rng)),
                    _ => IoOutcome::ReadError("permission denied".into()),
                }
            };
            Input::IoDone { op_id, outcome }
        }
    }
}

#[test]
fn random_interleavings_match_independent_reference_model() {
    const BODIES: [&str; 5] = ["v0", "v1", "v2", "ext", "other"];
    for case in 0..cases(2000, 20000) {
        let mut rng = Rng::new(case as u64 + 1);
        let init = if rng.one_in(4) {
            DiskState::Missing
        } else {
            disk(rng.pick(&BODIES))
        };
        let mut state = NoteState::new(init.clone(), 0);
        let mut model = RefNote::new(init, 0);
        let mut ops: Vec<(u64, bool)> = Vec::new();
        let mut next_rev = 0u64;

        for step in 0..(40 + rng.below(50)) {
            let input = random_input(&mut rng, &mut next_rev, &ops);
            let effects = state.apply(input.clone());
            let ctx = format!("case={case} step={step} input={input:?}");
            model.step_and_check(&input, &effects, &state, &ctx);
            if let Some(op) = model.active {
                let entry = (op.id(), matches!(op, RefOp::Write { .. }));
                if ops.last() != Some(&entry) {
                    ops.push(entry);
                }
            }
            if model.live_rev == 0 {
                next_rev = 0;
            }
        }
    }
}

/// A reset, which the model does not make.
#[test]
fn reset_clears_leased_flag() {
    let mut state = NoteState::new(disk("v0"), 0);
    state.apply(Input::LeaseChanged { leased: true });
    assert!(state.leased);
    state.reset(disk("v1"), 0);
    assert!(!state.leased, "reset must clear leased for the new page");
}
