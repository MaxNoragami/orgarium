use gpui::{AppContext, TestAppContext};
use notify::event::{Event, EventKind, ModifyKind};
use runtime::{
    FolderWatcher, IoPool, NotebookIndex, RawWatchEvent, WATCH_DEBOUNCE, WatchEvent,
    is_relevant_org, start_raw_watcher,
};
use std::fs;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[gpui::test]
async fn indexer_applies_disk_modifications_and_deletions(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let a = root.join("a.org");
    let b = root.join("b.org");
    fs::write(&a, "#+title: Alpha\n").unwrap();
    fs::write(&b, "#+title: Beta\n").unwrap();

    let index = cx.new(|_| NotebookIndex::new(root.clone(), IoPool::Background));
    index.update(cx, |idx, cx| idx.start_scan(cx));
    cx.run_until_parked();
    assert_eq!(index.read_with(cx, |i, _| i.snapshot().notes().len()), 2);

    // Externally rename title in a.org and delete b.org.
    fs::write(&a, "#+title: Alpha External\n").unwrap();
    fs::remove_file(&b).unwrap();
    index.update(cx, |idx, cx| {
        idx.apply_disk_changes(vec![a.clone(), b.clone()], cx)
    });
    cx.run_until_parked();

    let snap = index.read_with(cx, |i, _| i.snapshot());
    assert_eq!(snap.notes().len(), 1);
    assert_eq!(
        snap.title_of("file:a.org", &a).as_deref(),
        Some("Alpha External")
    );
    assert_eq!(snap.title_of("file:b.org", &a), None);
}

#[gpui::test]
async fn folder_watcher_coalesces_events_and_filters_hidden_paths(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (tx, rx) = async_channel::unbounded();

    let events = Arc::new(Mutex::new(Vec::<WatchEvent>::new()));
    let watcher = cx.update(|cx| FolderWatcher::from_channel(root.clone(), None, rx, cx));
    let log = Arc::clone(&events);
    let _sub = cx.update(|cx| {
        cx.subscribe(&watcher, move |_, ev: &WatchEvent, _| {
            log.lock().unwrap().push(ev.clone());
        })
    });

    let modify =
        |p| RawWatchEvent::Event(Event::new(EventKind::Modify(ModifyKind::Any)).add_path(p));
    let a = root.join("a.org");
    let b = root.join("b.org");
    tx.try_send(modify(root.join(".git/ignored.org"))).unwrap();
    tx.try_send(modify(root.join(".orgarium.1.tmp"))).unwrap();
    tx.try_send(modify(a.clone())).unwrap();
    tx.try_send(modify(b.clone())).unwrap();
    tx.try_send(modify(a.clone())).unwrap();

    cx.executor().advance_clock(WATCH_DEBOUNCE);
    cx.run_until_parked();

    assert_eq!(
        *events.lock().unwrap(),
        vec![WatchEvent::Changed(vec![a, b])]
    );

    // Watcher error triggers a full rescan event.
    tx.try_send(RawWatchEvent::Error).unwrap();
    cx.executor().advance_clock(WATCH_DEBOUNCE);
    cx.run_until_parked();
    assert_eq!(events.lock().unwrap().last(), Some(&WatchEvent::Rescan));
}

#[gpui::test]
async fn directory_create_rename_and_remove_trigger_rescan(cx: &mut TestAppContext) {
    use notify::event::{CreateKind, RemoveKind, RenameMode};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (tx, rx) = async_channel::unbounded();

    let events = Arc::new(Mutex::new(Vec::<WatchEvent>::new()));
    let watcher = cx.update(|cx| FolderWatcher::from_channel(root.clone(), None, rx, cx));
    let log = Arc::clone(&events);
    let _sub = cx.update(|cx| {
        cx.subscribe(&watcher, move |_, ev: &WatchEvent, _| {
            log.lock().unwrap().push(ev.clone());
        })
    });

    let cases = [
        Event::new(EventKind::Create(CreateKind::Folder)).add_path(root.join("sub")),
        Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::Both)))
            .add_path(root.join("old_dir"))
            .add_path(root.join("new_dir")),
        Event::new(EventKind::Remove(RemoveKind::Folder)).add_path(root.join("gone_dir")),
    ];
    for (i, ev) in cases.into_iter().enumerate() {
        events.lock().unwrap().clear();
        tx.try_send(RawWatchEvent::Event(ev)).unwrap();
        cx.executor().advance_clock(WATCH_DEBOUNCE);
        cx.run_until_parked();
        assert_eq!(
            *events.lock().unwrap(),
            vec![WatchEvent::Rescan],
            "case {i} must trigger Rescan"
        );
    }
}

#[test]
fn real_os_watcher_reports_org_changes_and_filters_hidden_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let hidden = root.join(".git");
    fs::create_dir_all(&hidden).unwrap();
    let note = root.join("note.org");
    fs::write(&note, "initial\n").unwrap();

    let (_watcher, rx) = start_raw_watcher(&root).unwrap();
    fs::write(hidden.join("ignored.org"), "hidden").unwrap();
    fs::write(root.join(".orgarium.1.tmp"), "temp").unwrap();
    fs::write(&note, "updated\n").unwrap();

    let mut saw_note = false;
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && !saw_note {
        if let Ok(RawWatchEvent::Event(ev)) = rx.try_recv() {
            for p in ev.paths {
                if is_relevant_org(&p, &root) {
                    assert_eq!(p, note);
                    saw_note = true;
                }
            }
        } else {
            std::thread::sleep(Duration::from_millis(15));
        }
    }
    assert!(saw_note, "OS watcher observed modification to note.org");
}

#[gpui::test]
async fn folder_watcher_spawn_returns_immediately_without_blocking(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("does-not-exist");
    let _watcher = cx.update(|cx| FolderWatcher::spawn(missing, IoPool::Background, cx));
    cx.run_until_parked();
}
