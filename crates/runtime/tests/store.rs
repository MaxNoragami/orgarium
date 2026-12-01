use gpui::{AppContext, TestAppContext};
use runtime::{
    AUTOSAVE_DELAY, CancelGuard, CanonicalPath, DocumentStore, FlushItem, IoPool, LeaveError,
    SaveError, SaveStatus, SessionEntry, StoreEvent, WriteCheck, WriterGate, compare_and_write,
    hash_bytes, load_session, read_note, save_session,
};
use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

#[test]
fn cancel_guard_flips_flag_when_dropped() {
    let (guard, flag) = CancelGuard::new();
    assert!(!flag.is_cancelled());
    drop(guard);
    assert!(flag.is_cancelled());
}

#[cfg(unix)]
#[test]
fn canonical_path_resolves_symlinks_and_uncreated_files() {
    let dir = tempfile::tempdir().unwrap();
    let real_dir = dir.path().canonicalize().unwrap();
    let target = real_dir.join("note.org");
    let alias = real_dir.join("alias.org");
    fs::write(&target, "hi").unwrap();
    std::os::unix::fs::symlink(&target, &alias).unwrap();

    assert_eq!(
        CanonicalPath::resolve(&alias).unwrap(),
        CanonicalPath::resolve(&target).unwrap()
    );

    let dir_link = real_dir.join("linkdir");
    std::os::unix::fs::symlink(&real_dir, &dir_link).unwrap();
    let missing_via_link = dir_link.join("brand_new.org");
    assert_eq!(
        CanonicalPath::resolve(&missing_via_link).unwrap().as_path(),
        real_dir.join("brand_new.org")
    );
}

#[test]
fn compare_and_write_detects_external_changes_and_leaves_disk_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let path = CanonicalPath::resolve(&dir.path().join("note.org")).unwrap();

    // Brand-new file with expected_base = None writes cleanly.
    let WriteCheck::Written(h1) = compare_and_write(&path, None, "v1").unwrap() else {
        panic!("expected Written");
    };
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "v1");

    // External modification causes Conflict without overwriting.
    fs::write(path.as_path(), "external").unwrap();
    let check = compare_and_write(&path, Some(h1), "v2").unwrap();
    assert_eq!(
        check,
        WriteCheck::Conflict {
            disk_text: Some("external".into()),
            disk_hash: Some(hash_bytes(b"external")),
        }
    );
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "external");

    // External deletion also reports Conflict instead of silently recreating.
    fs::remove_file(path.as_path()).unwrap();
    let deleted = compare_and_write(&path, Some(h1), "v2").unwrap();
    assert_eq!(
        deleted,
        WriteCheck::Conflict {
            disk_text: None,
            disk_hash: None,
        }
    );
}

#[gpui::test]
async fn writer_coalesces_edits_while_write_is_in_flight(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = CanonicalPath::resolve(&dir.path().join("note.org")).unwrap();
    fs::write(path.as_path(), "v0").unwrap();
    let (_, base) = read_note(&path).unwrap().unwrap();

    let (gate, ctrl) = WriterGate::pair();
    let store = cx.new(|_| {
        let mut s = DocumentStore::new(IoPool::Background).with_gate(gate);
        s.register(path.clone(), Some(base), 0);
        s
    });

    let t1 = store.update(cx, |s, cx| s.save_now(&path, 1, "v1".into(), cx));
    cx.run_until_parked();
    assert!(ctrl.try_take_started(), "write #1 paused at gate");
    assert_eq!(ctrl.writes(), 1);

    // While write #1 is in flight, v2 and v3 arrive; v2 must be coalesced into v3.
    let t2 = store.update(cx, |s, cx| s.save_now(&path, 2, "v2".into(), cx));
    let t3 = store.update(cx, |s, cx| s.save_now(&path, 3, "v3".into(), cx));
    cx.run_until_parked();
    assert_eq!(ctrl.writes(), 1, "only one write in flight at a time");

    // Release write #1 -> write #3 starts automatically with updated base hash.
    ctrl.release();
    cx.run_until_parked();
    assert_eq!(t1.await, Ok(()));
    assert!(ctrl.try_take_started(), "coalesced write #3 paused at gate");
    assert_eq!(ctrl.writes(), 2);

    // Release write #3 -> both t2 and t3 resolve and disk holds v3.
    ctrl.release();
    cx.run_until_parked();
    assert_eq!(t2.await, Ok(()));
    assert_eq!(t3.await, Ok(()));
    assert_eq!(ctrl.writes(), 2, "v2 was coalesced away");
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "v3");
    store.read_with(cx, |s, _| {
        assert!(s.is_clean(&path));
        assert_eq!(s.status(&path), Some(&SaveStatus::Clean));
    });
}

#[gpui::test]
async fn lease_blocks_prepare_leave_until_dropped(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = CanonicalPath::resolve(&dir.path().join("note.org")).unwrap();
    fs::write(path.as_path(), "orig").unwrap();
    let (_, base) = read_note(&path).unwrap().unwrap();

    let store = cx.new(|_| {
        let mut s = DocumentStore::new(IoPool::Background);
        s.register(path.clone(), Some(base), 0);
        s
    });

    let lease = store.read_with(cx, |s, _| s.lease(&path).unwrap());
    let blocked = store.update(cx, |s, cx| {
        s.prepare_leave(&path, 1, "draft".into(), false, cx)
    });
    assert_eq!(blocked.await, Err(LeaveError::Leased));
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "orig");

    drop(lease);
    let allowed = store.update(cx, |s, cx| {
        s.prepare_leave(&path, 1, "draft".into(), false, cx)
    });
    cx.run_until_parked();
    assert_eq!(allowed.await, Ok(()));
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "draft");
}

#[gpui::test]
async fn autosave_debounces_and_snapshots_text_only_once(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = CanonicalPath::resolve(&dir.path().join("note.org")).unwrap();
    fs::write(path.as_path(), "a").unwrap();
    let (_, base) = read_note(&path).unwrap().unwrap();

    let snapshots = Arc::new(AtomicUsize::new(0));
    let store = cx.new(|_| {
        let mut s = DocumentStore::new(IoPool::Background);
        s.register(path.clone(), Some(base), 0);
        s
    });

    for (rev, body) in [(1, "ab"), (2, "abc"), (3, "abcd")] {
        let count = Arc::clone(&snapshots);
        store.update(cx, |s, cx| {
            s.mark_edited(
                &path,
                rev,
                move |_| {
                    count.fetch_add(1, Ordering::Relaxed);
                    Some((rev, body.into()))
                },
                cx,
            );
        });
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
    }
    assert_eq!(snapshots.load(Ordering::Relaxed), 0);
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "a");

    cx.executor().advance_clock(AUTOSAVE_DELAY);
    cx.run_until_parked();
    assert_eq!(snapshots.load(Ordering::Relaxed), 1);
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "abcd");
}

#[gpui::test]
async fn external_edit_causes_conflict_status_and_event(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = CanonicalPath::resolve(&dir.path().join("note.org")).unwrap();
    fs::write(path.as_path(), "base").unwrap();
    let (_, base) = read_note(&path).unwrap().unwrap();

    let events = Arc::new(std::sync::Mutex::new(Vec::new()));
    let store = cx.new(|_| {
        let mut s = DocumentStore::new(IoPool::Background);
        s.register(path.clone(), Some(base), 0);
        s
    });
    let log = Arc::clone(&events);
    let _sub = cx.update(|cx| {
        cx.subscribe(&store, move |_, ev: &StoreEvent, _| {
            log.lock().unwrap().push(ev.clone());
        })
    });

    fs::write(path.as_path(), "from emacs").unwrap();
    let save = store.update(cx, |s, cx| s.save_now(&path, 1, "from app".into(), cx));
    cx.run_until_parked();
    assert_eq!(save.await, Err(SaveError::Conflict));
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "from emacs");
    store.read_with(cx, |s, _| {
        assert_eq!(s.status(&path), Some(&SaveStatus::Conflict));
    });
    assert_eq!(*events.lock().unwrap(), vec![StoreEvent::Conflict { path }]);
}

#[test]
fn blocking_pool_executes_off_the_calling_thread() {
    let caller = std::thread::current().id();
    let worker = futures::executor::block_on(blocking::unblock(|| std::thread::current().id()));
    assert_ne!(caller, worker);
}

#[test]
fn session_round_trips_open_notes_and_carets() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let file = root.join("state/session");
    assert!(load_session(&file).unwrap().is_empty());

    let a = root.join("a.org");
    let b = root.join("b.org");
    fs::write(&a, "alpha").unwrap();
    fs::write(&b, "beta").unwrap();
    let entries = vec![
        SessionEntry {
            path: CanonicalPath::resolve(&a).unwrap(),
            caret: 3,
        },
        SessionEntry {
            path: CanonicalPath::resolve(&b).unwrap(),
            caret: 42,
        },
    ];
    save_session(&file, &entries).unwrap();
    assert_eq!(load_session(&file).unwrap(), entries);
}

#[gpui::test]
async fn flush_all_saves_multiple_notes_and_respects_deadline(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let a = CanonicalPath::resolve(&dir.path().join("a.org")).unwrap();
    let b = CanonicalPath::resolve(&dir.path().join("b.org")).unwrap();
    fs::write(a.as_path(), "a0").unwrap();
    fs::write(b.as_path(), "b0").unwrap();
    let (_, ha) = read_note(&a).unwrap().unwrap();
    let (_, hb) = read_note(&b).unwrap().unwrap();

    let (gate, ctrl) = WriterGate::pair();
    let store = cx.new(|_| {
        let mut s = DocumentStore::new(IoPool::Background).with_gate(gate);
        s.register(a.clone(), Some(ha), 0);
        s.register(b.clone(), Some(hb), 0);
        s
    });

    // Pause both writes and advance past deadline -> flush_all times out cleanly.
    let timed = store.update(cx, |s, cx| {
        s.flush_all(
            vec![
                FlushItem {
                    path: a.clone(),
                    rev: 1,
                    text: "a1".into(),
                },
                FlushItem {
                    path: b.clone(),
                    rev: 1,
                    text: "b1".into(),
                },
            ],
            Duration::from_millis(500),
            cx,
        )
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
    assert!(matches!(timed.await, Err(SaveError::Io(_))));

    // Release the two paused writes so the store finishes them, then flush a second round cleanly.
    ctrl.release();
    ctrl.release();
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(a.as_path()).unwrap(), "a1");
    assert_eq!(fs::read_to_string(b.as_path()).unwrap(), "b1");

    let ok = store.update(cx, |s, cx| {
        s.flush_all(
            vec![
                FlushItem {
                    path: a.clone(),
                    rev: 2,
                    text: "a2".into(),
                },
                FlushItem {
                    path: b.clone(),
                    rev: 2,
                    text: "b2".into(),
                },
            ],
            Duration::from_secs(2),
            cx,
        )
    });
    cx.run_until_parked();
    ctrl.release();
    ctrl.release();
    cx.run_until_parked();
    assert_eq!(ok.await, Ok(()));
    assert_eq!(fs::read_to_string(a.as_path()).unwrap(), "a2");
    assert_eq!(fs::read_to_string(b.as_path()).unwrap(), "b2");
}
