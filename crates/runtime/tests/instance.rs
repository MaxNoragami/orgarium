use runtime::{CanonicalPath, InstanceRole, SingleInstance};
use std::fs;
use std::time::{Duration, Instant};

#[test]
fn secondary_launches_hand_off_to_primary_and_lock_releases_on_drop() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let a = root.join("a.org");
    let b = root.join("b.org");
    let c = root.join("c.org");
    fs::write(&a, "a").unwrap();
    fs::write(&b, "b").unwrap();
    fs::write(&c, "c").unwrap();
    let pa = CanonicalPath::resolve(&a).unwrap();
    let pb = CanonicalPath::resolve(&b).unwrap();
    let pc = CanonicalPath::resolve(&c).unwrap();

    let (guard, incoming) = match SingleInstance::acquire_in(&root, &pa) {
        InstanceRole::Primary { guard, incoming } => (guard, incoming),
        _ => panic!("first launch must become primary"),
    };

    // Secondary launches hand off their resolved paths over the local socket.
    assert!(matches!(
        SingleInstance::acquire_in(&root, &pb),
        InstanceRole::HandedOff
    ));
    assert!(matches!(
        SingleInstance::acquire_in(&root, &pc),
        InstanceRole::HandedOff
    ));

    let recv = |rx: &async_channel::Receiver<CanonicalPath>| {
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if let Ok(p) = rx.try_recv() {
                return p;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("timed out waiting for handed-off path");
    };
    assert_eq!(recv(&incoming), pb);
    assert_eq!(recv(&incoming), pc);

    // Dropping the guard releases the kernel lock so a new launch becomes primary.
    drop(guard);
    assert!(matches!(
        SingleInstance::acquire_in(&root, &pa),
        InstanceRole::Primary { .. }
    ));
}
