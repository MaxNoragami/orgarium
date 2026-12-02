use gpui::{AppContext, TestAppContext};
use runtime::test_support::IoPause;
use runtime::{CanonicalPath, SessionEntry, SessionWriter, load_session, save_session};
use std::fs;
use std::time::Duration;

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
    let writer = cx.new(|_| SessionWriter::new(file.clone()));
    let mk = |caret| {
        vec![SessionEntry {
            path: a.clone(),
            caret,
        }]
    };
    writer.update(cx, |w, cx| w.enqueue(mk(1), cx));
    cx.run_until_parked();
    assert!(pause.try_take_started());
    assert_eq!(pause.count(), 1);

    writer.update(cx, |w, cx| w.enqueue(mk(2), cx));
    let flushed = writer.update(cx, |w, cx| w.flush(mk(3), Duration::from_secs(2), cx));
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
