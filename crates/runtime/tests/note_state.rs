//! Deterministic scenario tests for `NoteState`.
use runtime::{
    ContentHash, DiskState, Effect, Input, IoOutcome, IoSlot, NoteState, Phase, SaveError,
    SaveMode, hash_bytes,
};
use std::sync::Arc;

fn disk(text: &str) -> DiskState {
    DiskState::Present {
        text: Arc::from(text),
        hash: hash_bytes(text.as_bytes()),
    }
}

fn hash(text: &str) -> ContentHash {
    hash_bytes(text.as_bytes())
}

#[test]
fn stale_watcher_read_after_save_is_rejected_and_never_overwrites_clean_save() {
    let mut state = NoteState::new(disk("v0"), 0);
    assert_eq!(
        state.apply(Input::DiskChanged),
        vec![Effect::StartRead { op_id: 1 }]
    );

    state.apply(Input::Edited { rev: 1 });
    assert_eq!(
        state.apply(Input::Flush {
            rev: 1,
            force: false
        }),
        vec![Effect::CancelDebounce]
    );

    assert_eq!(
        state.apply(Input::IoDone {
            op_id: 1,
            outcome: IoOutcome::ReadOk(disk("v0"))
        }),
        vec![Effect::StartWrite {
            op_id: 2,
            expected_base: Some(hash("v0")),
            mode: SaveMode::Normal,
        }]
    );

    let fx = state.apply(Input::IoDone {
        op_id: 2,
        outcome: IoOutcome::WriteOk {
            rev: 1,
            hash: hash("v1"),
            text: Arc::from("v1"),
        },
    });
    assert!(
        fx.iter()
            .any(|e| matches!(e, Effect::UpdateIndex { rev: 1, text } if &**text == "v1"))
    );
    assert!(state.is_clean());
    assert_eq!(state.base, disk("v1"));

    // Late/duplicate completion for op 1 with old v0 is dropped unconditionally.
    let stale = state.apply(Input::IoDone {
        op_id: 1,
        outcome: IoOutcome::ReadOk(disk("v0")),
    });
    assert!(stale.is_empty());
    assert!(state.is_clean());
    assert_eq!(state.base, disk("v1"));
}

#[test]
fn disk_change_while_writing_rechecks_after_write_and_detects_external_edit() {
    let mut state = NoteState::new(disk("v0"), 0);
    state.apply(Input::Edited { rev: 1 });
    let fx = state.apply(Input::DebounceFired);
    assert!(matches!(
        fx.as_slice(),
        [Effect::StartWrite { op_id: 1, .. }]
    ));

    assert!(state.apply(Input::DiskChanged).is_empty());

    let fx = state.apply(Input::IoDone {
        op_id: 1,
        outcome: IoOutcome::WriteOk {
            rev: 1,
            hash: hash("v1"),
            text: Arc::from("v1"),
        },
    });
    assert!(fx.contains(&Effect::StartRead { op_id: 2 }));

    let fx = state.apply(Input::IoDone {
        op_id: 2,
        outcome: IoOutcome::ReadOk(disk("v2")),
    });
    assert!(fx.iter().any(|e| matches!(
        e,
        Effect::ApplyReload { text, hash: h, .. } if &**text == "v2" && *h == hash("v2")
    )));
    assert_eq!(state.base, disk("v2"));
    assert!(state.is_clean());
}

#[test]
fn deleted_open_note_enters_explicit_missing_conflict_and_force_save_recovers() {
    let mut state = NoteState::new(disk("v0"), 0);
    assert_eq!(
        state.apply(Input::DiskChanged),
        vec![Effect::StartRead { op_id: 1 }]
    );

    let fx = state.apply(Input::IoDone {
        op_id: 1,
        outcome: IoOutcome::ReadOk(DiskState::Missing),
    });
    assert_eq!(state.phase, Phase::Conflict(DiskState::Missing));
    assert!(fx.contains(&Effect::CancelDebounce));
    assert!(fx.contains(&Effect::NotifyPhase));

    assert_eq!(
        state.apply(Input::Flush {
            rev: 0,
            force: false
        }),
        vec![Effect::FailWaiters {
            err: SaveError::Conflict,
            include_forced: false
        }]
    );

    let fx = state.apply(Input::Flush {
        rev: 0,
        force: true,
    });
    assert!(fx.contains(&Effect::StartWrite {
        op_id: 2,
        expected_base: Some(hash("v0")),
        mode: SaveMode::Force,
    }));
    state.apply(Input::IoDone {
        op_id: 2,
        outcome: IoOutcome::WriteOk {
            rev: 0,
            hash: hash("v0"),
            text: Arc::from("v0"),
        },
    });
    assert_eq!(state.phase, Phase::Synced);
    assert!(state.is_clean());
}

#[test]
fn lease_defers_disk_reload_and_triggers_recheck_immediately_on_release() {
    let mut state = NoteState::new(disk("v0"), 0);
    assert!(state.apply(Input::LeaseChanged { leased: true }).is_empty());
    assert!(state.apply(Input::DiskChanged).is_empty());
    assert_eq!(state.io, IoSlot::Idle);

    assert_eq!(
        state.apply(Input::LeaseChanged { leased: false }),
        vec![Effect::StartRead { op_id: 1 }]
    );

    state.apply(Input::LeaseChanged { leased: true });
    let fx = state.apply(Input::IoDone {
        op_id: 1,
        outcome: IoOutcome::ReadOk(disk("v1")),
    });
    assert!(fx.is_empty(), "must not reload while leased");
    assert_eq!(state.base, disk("v0"));

    assert_eq!(
        state.apply(Input::LeaseChanged { leased: false }),
        vec![Effect::StartRead { op_id: 2 }]
    );
    let fx = state.apply(Input::IoDone {
        op_id: 2,
        outcome: IoOutcome::ReadOk(disk("v1")),
    });
    assert!(fx.iter().any(|e| matches!(e, Effect::ApplyReload { .. })));
    assert_eq!(state.base, disk("v1"));
}

#[test]
fn keep_mine_queues_behind_in_flight_write_and_blocks_reload() {
    let mut state = NoteState::new(disk("v0"), 0);
    state.apply(Input::Edited { rev: 1 });
    state.apply(Input::Flush {
        rev: 1,
        force: false,
    });
    state.apply(Input::Flush {
        rev: 2,
        force: true,
    });
    assert!(state.apply(Input::ReloadRequested).is_empty());

    let fx = state.apply(Input::IoDone {
        op_id: 1,
        outcome: IoOutcome::WriteConflict(disk("external")),
    });
    assert!(fx.contains(&Effect::FailWaiters {
        err: SaveError::Conflict,
        include_forced: false
    }));
    assert!(fx.contains(&Effect::StartWrite {
        op_id: 2,
        expected_base: Some(hash("v0")),
        mode: SaveMode::Force,
    }));
}

#[test]
fn typing_during_user_reload_prevents_clobbering_new_edits() {
    let mut state = NoteState::new(disk("v0"), 0);
    state.apply(Input::Edited { rev: 1 });
    state.apply(Input::DiskChanged);
    state.apply(Input::IoDone {
        op_id: 1,
        outcome: IoOutcome::ReadOk(disk("ext")),
    });
    assert!(matches!(state.phase, Phase::Conflict(_)));

    let fx = state.apply(Input::ReloadRequested);
    assert!(fx.contains(&Effect::StartRead { op_id: 2 }));
    state.apply(Input::Edited { rev: 2 });

    let fx = state.apply(Input::IoDone {
        op_id: 2,
        outcome: IoOutcome::ReadOk(disk("ext")),
    });
    assert!(!fx.iter().any(|e| matches!(e, Effect::ApplyReload { .. })));
    assert_eq!(state.phase, Phase::Conflict(disk("ext")));
}

#[test]
fn reverting_disk_to_base_clears_conflict_and_rearms_autosave() {
    let mut state = NoteState::new(disk("v0"), 0);
    state.apply(Input::Edited { rev: 1 });
    state.apply(Input::DiskChanged);
    state.apply(Input::IoDone {
        op_id: 1,
        outcome: IoOutcome::ReadOk(disk("ext")),
    });
    assert!(matches!(state.phase, Phase::Conflict(_)));

    state.apply(Input::DiskChanged);
    let fx = state.apply(Input::IoDone {
        op_id: 2,
        outcome: IoOutcome::ReadOk(disk("v0")),
    });
    assert_eq!(state.phase, Phase::Dirty);
    assert!(fx.contains(&Effect::ArmDebounce));
    assert!(fx.contains(&Effect::NotifyPhase));
}

#[test]
fn reset_clears_leased_flag() {
    let mut state = NoteState::new(disk("v0"), 0);
    state.apply(Input::LeaseChanged { leased: true });
    assert!(state.leased);
    state.reset(disk("v1"), 0);
    assert!(!state.leased, "reset must clear leased for the new page");
}
