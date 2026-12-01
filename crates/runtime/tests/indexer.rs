use gpui::{AppContext, TestAppContext};
use notebook::Index;
use runtime::{CanonicalPath, IndexEvent, IoPool, NotebookIndex, WriterGate};
use std::fs;
use std::sync::{Arc, Mutex};

#[gpui::test]
async fn background_scan_publishes_batches_and_matches_full_scan(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for i in 0..5 {
        let path = root.join(format!("n{i}.org"));
        fs::write(
            &path,
            format!(":PROPERTIES:\n:ID: id-{i}\n:END:\n#+title: Note {i}\n"),
        )
        .unwrap();
    }

    let (gate, ctrl) = WriterGate::pair();
    let index = cx.new(|_| {
        NotebookIndex::new(root.clone(), IoPool::Background)
            .with_batch_size(2)
            .with_gate(gate)
    });
    let updates = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&updates);
    let _sub = cx.update(|cx| {
        cx.subscribe(&index, move |_, IndexEvent::Updated(snap), _| {
            log.lock()
                .unwrap()
                .push((snap.notes().len(), snap.is_ready()));
        })
    });

    index.update(cx, |idx, cx| idx.start_scan(cx));
    cx.run_until_parked();
    assert!(ctrl.try_take_started(), "batch 1 paused at gate");
    assert!(!index.read_with(cx, |i, _| i.snapshot().is_ready()));

    // Release 3 batches (2 + 2 + 1 = 5 notes).
    for expected in [2, 4, 5] {
        ctrl.release();
        cx.run_until_parked();
        assert_eq!(
            index.read_with(cx, |i, _| i.snapshot().notes().len()),
            expected
        );
    }

    let snap = index.read_with(cx, |i, _| i.snapshot());
    assert!(snap.is_ready());
    let reference = Index::scan(&root);
    assert_eq!(snap.notes(), reference.notes());
    assert_eq!(snap.lookup_id("ID-3"), Some(root.join("n3.org").as_path()));
    assert_eq!(
        snap.title_of("file:n2.org", &root.join("n0.org"))
            .as_deref(),
        Some("Note 2")
    );
    assert!(updates.lock().unwrap().len() >= 3);
}

#[gpui::test]
async fn update_from_doc_skips_rebuild_when_titles_and_ids_are_unchanged(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let path = CanonicalPath::resolve(&root.join("a.org")).unwrap();

    let index = cx.new(|_| NotebookIndex::new(root, IoPool::Background));
    let doc1 = org_syntax::parse("#+title: Alpha\n\nFirst body.\n");
    let changed1 = index.update(cx, |idx, cx| idx.update_from_doc(&path, &doc1, cx));
    assert!(changed1);
    let rev1 = index.read_with(cx, |i, _| i.snapshot().revision());

    // Editing paragraph body leaves title and IDs unchanged -> no snapshot rebuild.
    let doc2 = org_syntax::parse("#+title: Alpha\n\nSecond body with more prose.\n");
    let changed2 = index.update(cx, |idx, cx| idx.update_from_doc(&path, &doc2, cx));
    assert!(!changed2);
    assert_eq!(index.read_with(cx, |i, _| i.snapshot().revision()), rev1);

    // Changing the title publishes a new snapshot.
    let doc3 = org_syntax::parse("#+title: Alpha Renamed\n\nSecond body.\n");
    let changed3 = index.update(cx, |idx, cx| idx.update_from_doc(&path, &doc3, cx));
    assert!(changed3);
    let snap = index.read_with(cx, |i, _| i.snapshot());
    assert!(snap.revision() > rev1);
    assert_eq!(
        snap.title_of("file:a.org", path.as_path()).as_deref(),
        Some("Alpha Renamed")
    );
}

#[gpui::test]
async fn live_doc_override_wins_over_stale_scan_batch(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let file = root.join("a.org");
    fs::write(&file, "#+title: Old\n").unwrap();
    let path = CanonicalPath::resolve(&file).unwrap();

    let (gate, ctrl) = WriterGate::pair();
    let index = cx.new(|_| {
        NotebookIndex::new(root, IoPool::Background)
            .with_batch_size(1)
            .with_gate(gate)
    });

    index.update(cx, |idx, cx| idx.start_scan(cx));
    cx.run_until_parked();
    assert!(ctrl.try_take_started());

    // User edits title live while scan batch is paused.
    let live_doc = org_syntax::parse("#+title: Live New\n");
    index.update(cx, |idx, cx| idx.update_from_doc(&path, &live_doc, cx));

    ctrl.release();
    cx.run_until_parked();
    let snap = index.read_with(cx, |i, _| i.snapshot());
    assert!(snap.is_ready());
    assert_eq!(
        snap.title_of("file:a.org", path.as_path()).as_deref(),
        Some("Live New")
    );
}

#[gpui::test]
async fn rescan_removes_deleted_notes_and_clears_their_ids(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let a = root.join("a.org");
    let b = root.join("b.org");
    fs::write(&a, ":PROPERTIES:\n:ID: gone-id\n:END:\n#+title: A\n").unwrap();
    fs::write(&b, ":PROPERTIES:\n:ID: keep-id\n:END:\n#+title: B\n").unwrap();

    let index = cx.new(|_| NotebookIndex::new(root.clone(), IoPool::Background));
    index.update(cx, |idx, cx| idx.start_scan(cx));
    cx.run_until_parked();
    assert_eq!(
        index.read_with(cx, |i, _| i
            .snapshot()
            .lookup_id("gone-id")
            .map(ToOwned::to_owned)),
        Some(a.clone())
    );

    fs::remove_file(&a).unwrap();
    index.update(cx, |idx, cx| idx.start_scan(cx));
    cx.run_until_parked();

    let snap = index.read_with(cx, |i, _| i.snapshot());
    assert_eq!(snap.lookup_id("gone-id"), None);
    assert_eq!(snap.lookup_id("keep-id"), Some(b.as_path()));
    assert_eq!(snap.notes().len(), 1);
}

#[gpui::test]
async fn rescan_preserves_notes_newly_indexed_by_watcher_mid_scan(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let a = root.join("a.org");
    fs::write(
        &a,
        ":PROPERTIES:\n:ID: existing-id\n:END:\n#+title: Existing\n",
    )
    .unwrap();

    let (gate, ctrl) = WriterGate::pair();
    let index = cx.new(|_| {
        NotebookIndex::new(root.clone(), IoPool::Background)
            .with_batch_size(1)
            .with_gate(gate)
    });

    index.update(cx, |idx, cx| idx.start_scan(cx));
    cx.run_until_parked();
    assert!(
        ctrl.try_take_started(),
        "scan batch paused after enumeration"
    );

    // A new note is created after enumeration and indexed by the watcher before the scan finishes.
    let new_note = root.join("new.org");
    fs::write(
        &new_note,
        ":PROPERTIES:\n:ID: new-id\n:END:\n#+title: New Note\n",
    )
    .unwrap();
    index.update(cx, |idx, cx| {
        idx.apply_disk_changes(vec![new_note.clone()], cx)
    });
    cx.run_until_parked();
    assert_eq!(
        index.read_with(cx, |i, _| i
            .snapshot()
            .lookup_id("new-id")
            .map(ToOwned::to_owned)),
        Some(new_note.clone())
    );

    // Finishing the scan must NOT prune the newly watcher-indexed note.
    ctrl.release();
    cx.run_until_parked();
    let snap = index.read_with(cx, |i, _| i.snapshot());
    assert!(snap.is_ready());
    assert_eq!(snap.lookup_id("existing-id"), Some(a.as_path()));
    assert_eq!(snap.lookup_id("new-id"), Some(new_note.as_path()));
}

#[gpui::test]
async fn invalid_utf8_file_is_removed_to_match_index_scan(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let a = root.join("a.org");
    fs::write(&a, ":PROPERTIES:\n:ID: bad-utf8\n:END:\n#+title: Valid\n").unwrap();

    let index = cx.new(|_| NotebookIndex::new(root.clone(), IoPool::Background));
    index.update(cx, |idx, cx| idx.start_scan(cx));
    cx.run_until_parked();
    assert_eq!(
        index.read_with(cx, |i, _| i
            .snapshot()
            .lookup_id("bad-utf8")
            .map(ToOwned::to_owned)),
        Some(a.clone())
    );

    // Replace with invalid UTF-8: Index::scan omits it, so incremental refresh must too.
    fs::write(&a, [0xff, 0xfe, 0x00]).unwrap();
    index.update(cx, |idx, cx| idx.apply_disk_changes(vec![a.clone()], cx));
    cx.run_until_parked();

    let snap = index.read_with(cx, |i, _| i.snapshot());
    let reference = Index::scan(&root);
    assert_eq!(snap.notes(), reference.notes());
    assert_eq!(snap.lookup_id("bad-utf8"), None);
}
