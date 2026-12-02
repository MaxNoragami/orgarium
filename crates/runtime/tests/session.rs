use gpui::TestAppContext;
use runtime::test_support::IoPause;
use runtime::{CanonicalPath, SessionEntry, SessionWriter, load_session, save_session};
use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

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

#[cfg(unix)]
#[test]
fn session_round_trips_paths_with_newlines_tabs_and_non_utf8() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let file = root.join("session");
    let weird_nl = root.join("line1\nline2\twith%20.org");
    let weird_bytes = root.join(OsStr::from_bytes(b"raw_\xff\xfe.org"));
    fs::write(&weird_nl, "a").unwrap();
    fs::write(&weird_bytes, "b").unwrap();
    let entries = vec![
        SessionEntry {
            path: CanonicalPath::resolve(&weird_nl).unwrap(),
            caret: 7,
        },
        SessionEntry {
            path: CanonicalPath::resolve(&weird_bytes).unwrap(),
            caret: 19,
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

    let pause = IoPause::before();
    let mut writer = SessionWriter::new(file.clone());
    let bg = cx.background_executor.clone();
    let mk = |caret| {
        vec![SessionEntry {
            path: a.clone(),
            caret,
        }]
    };
    writer.enqueue(mk(1), &bg);
    cx.run_until_parked();
    assert!(pause.try_take_started());
    assert_eq!(pause.count(), 1);

    writer.enqueue(mk(2), &bg);
    let flushed = writer.flush(mk(3), &bg);
    cx.run_until_parked();
    assert_eq!(pause.count(), 1, "writes are strictly serialized");

    pause.release();
    cx.run_until_parked();
    assert!(pause.try_take_started(), "latest snapshot coalesced");
    assert_eq!(pause.count(), 2);

    pause.release();
    cx.run_until_parked();
    flushed.await;
    assert_eq!(load_session(&file).unwrap(), mk(3));
}

#[gpui::test]
async fn two_concurrent_flushes_both_wait_for_in_flight_write(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let file = root.join("session");
    let a = CanonicalPath::resolve(&root.join("a.org")).unwrap();
    fs::write(a.as_path(), "alpha").unwrap();

    let pause = IoPause::before();
    let mut writer = SessionWriter::new(file.clone());
    let bg = cx.background_executor.clone();
    let mk = |caret| {
        vec![SessionEntry {
            path: a.clone(),
            caret,
        }]
    };

    let done1 = Arc::new(AtomicBool::new(false));
    let done2 = Arc::new(AtomicBool::new(false));
    let (d1, d2) = (Arc::clone(&done1), Arc::clone(&done2));

    let f1 = writer.flush(mk(1), &bg);
    let t1 = bg.spawn(async move {
        f1.await;
        d1.store(true, Ordering::Release);
    });
    cx.run_until_parked();
    assert!(pause.try_take_started(), "write #1 paused");

    let f2 = writer.flush(mk(2), &bg);
    let t2 = bg.spawn(async move {
        f2.await;
        d2.store(true, Ordering::Release);
    });
    cx.run_until_parked();
    assert!(
        !done1.load(Ordering::Acquire),
        "flush #1 must wait while write is in flight"
    );
    assert!(
        !done2.load(Ordering::Acquire),
        "flush #2 must wait while write is in flight"
    );

    pause.release();
    cx.run_until_parked();
    assert!(pause.try_take_started(), "write #2 paused");
    assert!(!done1.load(Ordering::Acquire));
    assert!(!done2.load(Ordering::Acquire));

    pause.release();
    cx.run_until_parked();
    t1.await;
    t2.await;
    assert!(done1.load(Ordering::Acquire));
    assert!(done2.load(Ordering::Acquire));
    assert_eq!(load_session(&file).unwrap(), mk(2));
}
