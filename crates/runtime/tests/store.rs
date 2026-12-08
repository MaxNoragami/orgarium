use gpui::{AppContext, TestAppContext};
use runtime::test_support::IoPause;
use runtime::{
    AUTOSAVE_DELAY, CanonicalPath, DiskState, DocumentStore, Input, NoteReader, Phase, SaveError,
    StoreEvent, compare_and_write, hash_bytes, read_note,
};
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn buf_reader(buf: &Arc<Mutex<(u64, String)>>) -> NoteReader {
    let (b1, b2) = (Arc::clone(buf), Arc::clone(buf));
    NoteReader::new(
        move |_| Some(b1.lock().unwrap().0),
        move |_| Some(b2.lock().unwrap().clone()),
    )
}

#[cfg(unix)]
#[test]
fn canonical_path_resolves_symlinks_and_uncreated_files() {
    let dir = tempfile::tempdir().unwrap();
    let real_dir = runtime::canonicalize(dir.path()).unwrap();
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

    let h1 = compare_and_write(&path, None, "v1").unwrap().unwrap();
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "v1");

    fs::write(path.as_path(), "external").unwrap();
    let check = compare_and_write(&path, Some(h1), "v2").unwrap();
    assert_eq!(
        check,
        Err(DiskState::Present {
            text: Arc::from("external"),
            hash: hash_bytes(b"external"),
        })
    );
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "external");

    fs::remove_file(path.as_path()).unwrap();
    let deleted = compare_and_write(&path, Some(h1), "v2").unwrap();
    assert_eq!(deleted, Err(DiskState::Missing));
}

#[gpui::test]
async fn writer_coalesces_edits_while_write_is_in_flight(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = CanonicalPath::resolve(&dir.path().join("note.org")).unwrap();
    fs::write(path.as_path(), "v0").unwrap();
    let base = read_note(&path).unwrap();
    let buf = Arc::new(Mutex::new((0, "v0".to_owned())));

    let pause = IoPause::before();
    let store = cx.new(|_| {
        let mut s = DocumentStore::new();
        s.register(path.clone(), base, 0, buf_reader(&buf));
        s
    });

    *buf.lock().unwrap() = (1, "v1".into());
    let t1 = store.update(cx, |s, cx| s.flush_one(&path, false, false, cx));
    cx.run_until_parked();
    assert!(pause.try_take_started(), "write #1 paused");
    assert_eq!(pause.count(), 1);

    *buf.lock().unwrap() = (2, "v2".into());
    let t2 = store.update(cx, |s, cx| s.flush_one(&path, false, false, cx));
    *buf.lock().unwrap() = (3, "v3".into());
    let t3 = store.update(cx, |s, cx| s.flush_one(&path, false, false, cx));
    cx.run_until_parked();
    assert_eq!(pause.count(), 1, "only one write in flight at a time");

    pause.release();
    cx.run_until_parked();
    assert!(pause.try_take_started(), "coalesced write #3 paused");
    assert_eq!(pause.count(), 2);

    pause.release();
    cx.run_until_parked();
    assert_eq!(t1.await, Ok(3));
    assert_eq!(t2.await, Ok(3));
    assert_eq!(t3.await, Ok(3));
    assert_eq!(pause.count(), 2, "v2 was coalesced away");
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "v3");
    store.read_with(cx, |s, cx| {
        assert!(s.is_clean(&path, cx));
        assert_eq!(s.state(&path).map(|st| &st.phase), Some(&Phase::Synced));
    });
}

#[gpui::test]
async fn edit_between_disk_commit_and_result_delivery_is_flushed(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = CanonicalPath::resolve(&dir.path().join("note.org")).unwrap();
    fs::write(path.as_path(), "v0").unwrap();
    let base = read_note(&path).unwrap();
    let buf = Arc::new(Mutex::new((1u64, "v1".to_owned())));

    let pause = IoPause::after_commit();
    let store = cx.new(|_| {
        let mut s = DocumentStore::new();
        s.register(path.clone(), base, 0, buf_reader(&buf));
        s
    });

    let save = store.update(cx, |s, cx| s.flush_one(&path, false, false, cx));
    cx.run_until_parked();
    assert!(pause.try_take_started(), "paused after disk commit");
    assert_eq!(
        fs::read_to_string(path.as_path()).unwrap(),
        "v1",
        "v1 already committed to disk before result reached UI thread"
    );

    *buf.lock().unwrap() = (2, "v2".into());
    store.update(cx, |s, cx| s.send(&path, Input::Edited { rev: 2 }, cx));
    pause.disarm();
    pause.release();
    cx.run_until_parked();

    assert_eq!(save.await, Ok(2));
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "v2");
    store.read_with(cx, |s, cx| assert!(s.is_clean(&path, cx)));
}

#[gpui::test]
async fn force_save_queues_behind_in_flight_write_without_racing(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = CanonicalPath::resolve(&dir.path().join("note.org")).unwrap();
    fs::write(path.as_path(), "base").unwrap();
    let base = read_note(&path).unwrap();
    let buf = Arc::new(Mutex::new((1, "first".to_owned())));

    let pause = IoPause::before();
    let store = cx.new(|_| {
        let mut s = DocumentStore::new();
        s.register(path.clone(), base, 0, buf_reader(&buf));
        s
    });

    let normal = store.update(cx, |s, cx| s.flush_one(&path, false, false, cx));
    cx.run_until_parked();
    assert!(pause.try_take_started());
    assert_eq!(pause.count(), 1);

    fs::write(path.as_path(), "external").unwrap();
    *buf.lock().unwrap() = (2, "mine".into());
    let forced = store.update(cx, |s, cx| s.flush_one(&path, true, false, cx));
    cx.run_until_parked();
    assert_eq!(
        pause.count(),
        1,
        "forced write must wait for in-flight write"
    );

    pause.release();
    cx.run_until_parked();
    assert_eq!(normal.await, Err(SaveError::Conflict));
    assert!(
        pause.try_take_started(),
        "queued forced write started after #1"
    );
    assert_eq!(pause.count(), 2);

    pause.release();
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
    let base = read_note(&path).unwrap();
    let buf = Arc::new(Mutex::new((1, "draft".to_owned())));

    let store = cx.new(|_| {
        let mut s = DocumentStore::new();
        s.register(path.clone(), base, 0, buf_reader(&buf));
        s
    });

    store.update(cx, |s, cx| {
        s.send(&path, Input::LeaseChanged { leased: true }, cx)
    });
    let blocked = store.update(cx, |s, cx| s.flush_one(&path, false, true, cx));
    assert_eq!(blocked.await, Err(SaveError::Leased));
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "orig");

    store.update(cx, |s, cx| {
        s.send(&path, Input::LeaseChanged { leased: false }, cx)
    });
    let allowed = store.update(cx, |s, cx| s.flush_one(&path, false, true, cx));
    cx.run_until_parked();
    assert_eq!(allowed.await, Ok(1));
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "draft");
}

#[gpui::test]
async fn autosave_debounces_and_snapshots_text_only_once(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = CanonicalPath::resolve(&dir.path().join("note.org")).unwrap();
    fs::write(path.as_path(), "a").unwrap();
    let base = read_note(&path).unwrap();

    let buf = Arc::new(Mutex::new((0u64, "a".to_owned())));
    let snapshots = Arc::new(AtomicUsize::new(0));
    let reader = {
        let (b1, b2, c) = (Arc::clone(&buf), Arc::clone(&buf), Arc::clone(&snapshots));
        NoteReader::new(
            move |_| Some(b1.lock().unwrap().0),
            move |_| {
                c.fetch_add(1, Ordering::Relaxed);
                Some(b2.lock().unwrap().clone())
            },
        )
    };
    let store = cx.new(|_| {
        let mut s = DocumentStore::new();
        s.register(path.clone(), base, 0, reader);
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
    let base = read_note(&path).unwrap();
    let buf = Arc::new(Mutex::new((1, "from app".to_owned())));

    let events = Arc::new(Mutex::new(Vec::new()));
    let store = cx.new(|_| {
        let mut s = DocumentStore::new();
        s.register(path.clone(), base, 0, buf_reader(&buf));
        s
    });
    let log = Arc::clone(&events);
    let _sub = cx.update(|cx| {
        cx.subscribe(&store, move |_, ev: &StoreEvent, _| {
            log.lock().unwrap().push(ev.clone());
        })
    });

    fs::write(path.as_path(), "from emacs").unwrap();
    let save = store.update(cx, |s, cx| s.flush_one(&path, false, false, cx));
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

#[gpui::test]
async fn flush_all_saves_multiple_notes(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let a = CanonicalPath::resolve(&dir.path().join("a.org")).unwrap();
    let b = CanonicalPath::resolve(&dir.path().join("b.org")).unwrap();
    fs::write(a.as_path(), "a0").unwrap();
    fs::write(b.as_path(), "b0").unwrap();
    let (da, db) = (read_note(&a).unwrap(), read_note(&b).unwrap());
    let ba = Arc::new(Mutex::new((1u64, "a1".to_owned())));
    let bb = Arc::new(Mutex::new((1u64, "b1".to_owned())));

    let pause = IoPause::before();
    let store = cx.new(|_| {
        let mut s = DocumentStore::new();
        s.register(a.clone(), da, 0, buf_reader(&ba));
        s.register(b.clone(), db, 0, buf_reader(&bb));
        s
    });

    let ok = store.update(cx, |s, cx| {
        s.flush(vec![a.clone(), b.clone()], false, false, cx)
    });
    cx.run_until_parked();
    pause.release();
    pause.release();
    cx.run_until_parked();
    assert!(ok.await.is_ok());
    assert_eq!(fs::read_to_string(a.as_path()).unwrap(), "a1");
    assert_eq!(fs::read_to_string(b.as_path()).unwrap(), "b1");
}

#[gpui::test]
async fn reload_is_not_overwritten_by_pending_flush_waiter(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = CanonicalPath::resolve(&dir.path().join("note.org")).unwrap();
    fs::write(path.as_path(), "v0").unwrap();
    let base = read_note(&path).unwrap();
    let buf = Arc::new(Mutex::new((5u64, "v0".to_owned())));

    let pause = IoPause::before();
    let store = cx.new(|_| {
        let mut s = DocumentStore::new();
        s.register(path.clone(), base, 5, buf_reader(&buf));
        s
    });

    fs::write(path.as_path(), "external").unwrap();
    store.update(cx, |s, cx| s.send(&path, Input::DiskChanged, cx));
    cx.run_until_parked();
    assert!(pause.try_take_started(), "disk read paused");
    assert_eq!(pause.count(), 1);

    let flush = store.update(cx, |s, cx| s.flush_one(&path, false, false, cx));
    cx.run_until_parked();
    assert_eq!(pause.count(), 1, "flush waits behind in-flight read");

    let buf_reload = Arc::clone(&buf);
    let path_reload = path.clone();
    let _sub = cx.update(|cx| {
        cx.subscribe(&store, move |s, ev: &StoreEvent, cx| {
            if let StoreEvent::Reload { path, text, .. } = ev
                && *path == path_reload
            {
                *buf_reload.lock().unwrap() = (0, text.to_string());
                let p = path.clone();
                s.update(cx, |s, _| s.rebind_reader(&p, buf_reader(&buf_reload)));
            }
        })
    });

    pause.disarm();
    pause.release();
    cx.run_until_parked();

    assert_eq!(flush.await, Ok(0));
    assert_eq!(
        fs::read_to_string(path.as_path()).unwrap(),
        "external",
        "pending flush must not overwrite external reload"
    );
    assert_eq!(
        pause.count(),
        1,
        "reload must not trigger a follow-up write"
    );
    store.read_with(cx, |s, cx| {
        assert!(s.is_clean(&path, cx));
        assert_eq!(s.state(&path).map(|st| &st.phase), Some(&Phase::Synced));
    });
}

#[gpui::test]
async fn rebind_under_preserves_dirty_edits_and_avoids_missing_conflict(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = runtime::canonicalize(dir.path()).unwrap();
    let old = CanonicalPath::resolve(&root.join("a.org")).unwrap();
    let next = CanonicalPath::from_resolved(root.join("b.org"));
    fs::write(old.as_path(), "v0").unwrap();
    let base = read_note(&old).unwrap();
    let buf = Arc::new(Mutex::new((0u64, "v0".to_owned())));
    let store = cx.new(|_| {
        let mut s = DocumentStore::new();
        s.register(old.clone(), base, 0, buf_reader(&buf));
        s
    });

    // Rename on disk and rebind open doc; watcher firing on old path must not cause Missing conflict.
    fs::rename(old.as_path(), next.as_path()).unwrap();
    let moved = store.update(cx, |s, cx| {
        s.rebind_under(old.as_path(), next.as_path(), cx)
    });
    assert_eq!(moved, vec![(old.clone(), next.clone())]);
    store.update(cx, |s, cx| {
        s.notify_watch_event(
            &runtime::WatchEvent::Changed(vec![old.as_path().to_path_buf()]),
            cx,
        )
    });
    cx.run_until_parked();
    store.read_with(cx, |s, _| {
        assert!(s.state(&old).is_none());
        assert_eq!(s.state(&next).map(|st| &st.phase), Some(&Phase::Synced));
    });

    // Subsequent edits save to the new path.
    *buf.lock().unwrap() = (1, "v1".to_owned());
    store.update(cx, |s, cx| s.send(&next, Input::Edited { rev: 1 }, cx));
    cx.executor().advance_clock(AUTOSAVE_DELAY);
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(next.as_path()).unwrap(), "v1");
    assert!(!old.as_path().exists());
}

#[gpui::test]
async fn invalid_utf8_enters_same_error_phase_on_reload_and_save(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let a = CanonicalPath::resolve(&dir.path().join("reload.org")).unwrap();
    let b = CanonicalPath::resolve(&dir.path().join("save.org")).unwrap();
    fs::write(a.as_path(), "v0").unwrap();
    fs::write(b.as_path(), "v0").unwrap();
    let (da, db) = (read_note(&a).unwrap(), read_note(&b).unwrap());
    let ba = Arc::new(Mutex::new((0u64, "v0".to_owned())));
    let bb = Arc::new(Mutex::new((1u64, "mine".to_owned())));
    let store = cx.new(|_| {
        let mut s = DocumentStore::new();
        s.register(a.clone(), da, 0, buf_reader(&ba));
        s.register(b.clone(), db, 0, buf_reader(&bb));
        s
    });

    let bad = [0xff, 0xfe];
    fs::write(a.as_path(), bad).unwrap();
    fs::write(b.as_path(), bad).unwrap();

    store.update(cx, |s, cx| s.send(&a, Input::DiskChanged, cx));
    let save = store.update(cx, |s, cx| s.flush_one(&b, false, false, cx));
    cx.run_until_parked();

    let Err(SaveError::Io(save_msg)) = save.await else {
        panic!("expected SaveError::Io on invalid UTF-8");
    };
    let expected = Phase::Error(save_msg);
    store.read_with(cx, |s, _| {
        assert_eq!(s.state(&a).map(|st| &st.phase), Some(&expected));
        assert_eq!(s.state(&b).map(|st| &st.phase), Some(&expected));
    });

    store.update(cx, |s, cx| s.send(&a, Input::ReloadRequested, cx));
    cx.run_until_parked();
    store.read_with(cx, |s, _| {
        assert_eq!(s.state(&a).map(|st| &st.phase), Some(&expected));
    });
    assert_eq!(fs::read(a.as_path()).unwrap(), bad);
    assert_eq!(fs::read(b.as_path()).unwrap(), bad);
}
