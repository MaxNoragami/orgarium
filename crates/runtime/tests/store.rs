use gpui::{AppContext, TestAppContext};
use runtime::{
    AUTOSAVE_DELAY, CancelGuard, CanonicalPath, DiskState, DocumentStore, Input, IoPool,
    LeaveError, NoteReader, Phase, SaveError, SessionEntry, SessionWriter, StoreEvent, WriteCheck,
    WriterGate, compare_and_write, hash_bytes, load_session, read_note, save_session,
};
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn buf_reader(buf: &Arc<Mutex<(u64, String)>>) -> NoteReader {
    let b1 = Arc::clone(buf);
    let b2 = Arc::clone(buf);
    NoteReader::new(
        move |_| Some(b1.lock().unwrap().0),
        move |_| Some(b2.lock().unwrap().clone()),
    )
}

fn present(text: &str, hash: runtime::ContentHash) -> DiskState {
    DiskState::Present {
        text: Arc::from(text),
        hash,
    }
}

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

    let WriteCheck::Written(h1) = compare_and_write(&path, None, "v1").unwrap() else {
        panic!("expected Written");
    };
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "v1");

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
    let buf = Arc::new(Mutex::new((0, "v0".to_owned())));

    let (gate, ctrl) = WriterGate::pair();
    let store = cx.new(|cx| {
        let mut s = DocumentStore::new(IoPool::Background).with_gate(gate);
        s.register(
            path.clone(),
            None,
            present("v0", base),
            0,
            buf_reader(&buf),
            cx,
        )
        .unwrap();
        s
    });

    *buf.lock().unwrap() = (1, "v1".into());
    let t1 = store.update(cx, |s, cx| s.save_now(&path, cx));
    cx.run_until_parked();
    assert!(ctrl.try_take_started(), "write #1 paused at gate");
    assert_eq!(ctrl.writes(), 1);

    *buf.lock().unwrap() = (2, "v2".into());
    let t2 = store.update(cx, |s, cx| s.save_now(&path, cx));
    *buf.lock().unwrap() = (3, "v3".into());
    let t3 = store.update(cx, |s, cx| s.save_now(&path, cx));
    cx.run_until_parked();
    assert_eq!(ctrl.writes(), 1, "only one write in flight at a time");

    ctrl.release();
    cx.run_until_parked();
    assert!(ctrl.try_take_started(), "coalesced write #3 paused at gate");
    assert_eq!(ctrl.writes(), 2);

    ctrl.release();
    cx.run_until_parked();
    assert_eq!(t1.await, Ok(3));
    assert_eq!(t2.await, Ok(3));
    assert_eq!(t3.await, Ok(3));
    assert_eq!(ctrl.writes(), 2, "v2 was coalesced away");
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "v3");
    store.read_with(cx, |s, cx| {
        assert!(s.is_clean(&path, cx));
        assert_eq!(s.state(&path).map(|st| &st.phase), Some(&Phase::Synced));
    });
}

#[gpui::test]
async fn force_save_queues_behind_in_flight_write_without_racing(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = CanonicalPath::resolve(&dir.path().join("note.org")).unwrap();
    fs::write(path.as_path(), "base").unwrap();
    let (_, base) = read_note(&path).unwrap().unwrap();
    let buf = Arc::new(Mutex::new((1, "first".to_owned())));

    let (gate, ctrl) = WriterGate::pair();
    let store = cx.new(|cx| {
        let mut s = DocumentStore::new(IoPool::Background).with_gate(gate);
        s.register(
            path.clone(),
            None,
            present("base", base),
            0,
            buf_reader(&buf),
            cx,
        )
        .unwrap();
        s
    });

    let normal = store.update(cx, |s, cx| s.save_now(&path, cx));
    cx.run_until_parked();
    assert!(ctrl.try_take_started());
    assert_eq!(ctrl.writes(), 1);

    // Disk changes externally AND user triggers Keep mine while write #1 is still in flight.
    fs::write(path.as_path(), "external").unwrap();
    *buf.lock().unwrap() = (2, "mine".into());
    let forced = store.update(cx, |s, cx| s.force_save(&path, cx));
    cx.run_until_parked();
    assert_eq!(
        ctrl.writes(),
        1,
        "forced write must wait for in-flight write"
    );

    // Releasing write #1 hits Conflict and immediately launches the queued forced write.
    ctrl.release();
    cx.run_until_parked();
    assert_eq!(normal.await, Err(SaveError::Conflict));
    assert!(
        ctrl.try_take_started(),
        "queued forced write started after #1"
    );
    assert_eq!(ctrl.writes(), 2);

    ctrl.release();
    cx.run_until_parked();
    assert_eq!(forced.await, Ok(2));
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "mine");
    store.read_with(cx, |s, cx| {
        assert!(s.is_clean(&path, cx));
        assert_eq!(s.state(&path).map(|st| &st.phase), Some(&Phase::Synced));
    });
}

#[gpui::test]
async fn lease_blocks_prepare_leave_until_dropped(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = CanonicalPath::resolve(&dir.path().join("note.org")).unwrap();
    fs::write(path.as_path(), "orig").unwrap();
    let (_, base) = read_note(&path).unwrap().unwrap();
    let buf = Arc::new(Mutex::new((1, "draft".to_owned())));

    let store = cx.new(|cx| {
        let mut s = DocumentStore::new(IoPool::Background);
        s.register(
            path.clone(),
            None,
            present("orig", base),
            0,
            buf_reader(&buf),
            cx,
        )
        .unwrap();
        s
    });

    store.update(cx, |s, cx| {
        s.send(&path, Input::LeaseChanged { leased: true }, cx)
    });
    let blocked = store.update(cx, |s, cx| s.prepare_leave(&path, cx));
    assert_eq!(blocked.await, Err(LeaveError::Leased));
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "orig");

    store.update(cx, |s, cx| {
        s.send(&path, Input::LeaseChanged { leased: false }, cx)
    });
    let allowed = store.update(cx, |s, cx| s.prepare_leave(&path, cx));
    cx.run_until_parked();
    assert_eq!(allowed.await, Ok(1));
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "draft");
}

#[gpui::test]
async fn autosave_debounces_and_snapshots_text_only_once(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = CanonicalPath::resolve(&dir.path().join("note.org")).unwrap();
    fs::write(path.as_path(), "a").unwrap();
    let (_, base) = read_note(&path).unwrap().unwrap();

    let buf = Arc::new(Mutex::new((0u64, "a".to_owned())));
    let snapshots = Arc::new(AtomicUsize::new(0));
    let reader = {
        let b1 = Arc::clone(&buf);
        let b2 = Arc::clone(&buf);
        let c = Arc::clone(&snapshots);
        NoteReader::new(
            move |_| Some(b1.lock().unwrap().0),
            move |_| {
                c.fetch_add(1, Ordering::Relaxed);
                Some(b2.lock().unwrap().clone())
            },
        )
    };
    let store = cx.new(|cx| {
        let mut s = DocumentStore::new(IoPool::Background);
        s.register(path.clone(), None, present("a", base), 0, reader, cx)
            .unwrap();
        s
    });

    for (rev, body) in [(1, "ab"), (2, "abc"), (3, "abcd")] {
        *buf.lock().unwrap() = (rev, body.into());
        store.update(cx, |s, cx| s.send(&path, Input::Edited { rev }, cx));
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
    let buf = Arc::new(Mutex::new((1, "from app".to_owned())));

    let events = Arc::new(Mutex::new(Vec::new()));
    let store = cx.new(|cx| {
        let mut s = DocumentStore::new(IoPool::Background);
        s.register(
            path.clone(),
            None,
            present("base", base),
            0,
            buf_reader(&buf),
            cx,
        )
        .unwrap();
        s
    });
    let log = Arc::clone(&events);
    let _sub = cx.update(|cx| {
        cx.subscribe(&store, move |_, ev: &StoreEvent, _| {
            log.lock().unwrap().push(ev.clone());
        })
    });

    fs::write(path.as_path(), "from emacs").unwrap();
    let save = store.update(cx, |s, cx| s.save_now(&path, cx));
    cx.run_until_parked();
    assert_eq!(save.await, Err(SaveError::Conflict));
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "from emacs");
    let expected_disk = DiskState::Present {
        text: Arc::from("from emacs"),
        hash: hash_bytes(b"from emacs"),
    };
    store.read_with(cx, |s, _| {
        assert_eq!(
            s.state(&path).map(|st| &st.phase),
            Some(&Phase::Conflict(expected_disk.clone()))
        );
    });
    assert_eq!(
        *events.lock().unwrap(),
        vec![StoreEvent::PhaseChanged {
            path,
            phase: Phase::Conflict(expected_disk),
        }]
    );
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
async fn session_writer_serializes_and_coalesces_writes(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let file = root.join("session");
    let a = CanonicalPath::resolve(&root.join("a.org")).unwrap();
    fs::write(a.as_path(), "alpha").unwrap();

    let (gate, ctrl) = WriterGate::pair();
    let writer = cx.new(|_| SessionWriter::new(file.clone(), IoPool::Background).with_gate(gate));

    let mk = |caret| {
        vec![SessionEntry {
            path: a.clone(),
            caret,
        }]
    };
    writer.update(cx, |w, cx| w.enqueue(mk(1), cx));
    cx.run_until_parked();
    assert!(ctrl.try_take_started());
    assert_eq!(ctrl.writes(), 1);

    writer.update(cx, |w, cx| w.enqueue(mk(2), cx));
    let flushed = writer.update(cx, |w, cx| w.flush(mk(3), Duration::from_secs(2), cx));
    cx.run_until_parked();
    assert_eq!(ctrl.writes(), 1, "writes are strictly serialized");

    ctrl.release();
    cx.run_until_parked();
    assert!(
        ctrl.try_take_started(),
        "latest snapshot coalesced and started"
    );
    assert_eq!(ctrl.writes(), 2);

    ctrl.release();
    cx.run_until_parked();
    flushed.await;
    assert_eq!(load_session(&file).unwrap(), mk(3));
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
    let ba = Arc::new(Mutex::new((1u64, "a1".to_owned())));
    let bb = Arc::new(Mutex::new((1u64, "b1".to_owned())));

    let (gate, ctrl) = WriterGate::pair();
    let store = cx.new(|cx| {
        let mut s = DocumentStore::new(IoPool::Background).with_gate(gate);
        s.register(a.clone(), None, present("a0", ha), 0, buf_reader(&ba), cx)
            .unwrap();
        s.register(b.clone(), None, present("b0", hb), 0, buf_reader(&bb), cx)
            .unwrap();
        s
    });

    let timed = store.update(cx, |s, cx| {
        s.flush_all(vec![a.clone(), b.clone()], Duration::from_millis(500), cx)
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
    assert!(matches!(timed.await, Err(SaveError::Io(_))));

    ctrl.release();
    ctrl.release();
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(a.as_path()).unwrap(), "a1");
    assert_eq!(fs::read_to_string(b.as_path()).unwrap(), "b1");

    *ba.lock().unwrap() = (2, "a2".into());
    *bb.lock().unwrap() = (2, "b2".into());
    let ok = store.update(cx, |s, cx| {
        s.flush_all(vec![a.clone(), b.clone()], Duration::from_secs(2), cx)
    });
    cx.run_until_parked();
    ctrl.release();
    ctrl.release();
    cx.run_until_parked();
    assert!(ok.await.is_ok());
    assert_eq!(fs::read_to_string(a.as_path()).unwrap(), "a2");
    assert_eq!(fs::read_to_string(b.as_path()).unwrap(), "b2");
}
