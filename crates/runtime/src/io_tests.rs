use super::*;

#[test]
fn compare_and_write_revalidates_after_staging_temp_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = CanonicalPath::resolve(&dir.path().join("note.org")).unwrap();
    fs::write(path.as_path(), "base").unwrap();
    let res = compare_and_write_inner(&path, Some(hash_bytes(b"base")), "mine", || {
        fs::write(path.as_path(), "external-mid-write").unwrap();
    })
    .unwrap();
    assert_eq!(
        res,
        Err(DiskState::Present {
            text: Arc::from("external-mid-write"),
            hash: hash_bytes(b"external-mid-write"),
        })
    );
    assert_eq!(
        fs::read_to_string(path.as_path()).unwrap(),
        "external-mid-write"
    );
}

#[test]
fn create_new_detects_race_after_staging_without_replacing_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = CanonicalPath::resolve(&dir.path().join("fresh.org")).unwrap();
    let res = compare_and_write_inner(&path, None, "mine", || {
        fs::write(path.as_path(), "raced").unwrap();
    })
    .unwrap();
    assert_eq!(
        res,
        Err(DiskState::Present {
            text: Arc::from("raced"),
            hash: hash_bytes(b"raced"),
        })
    );
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "raced");
}

#[test]
fn compare_and_write_mid_write_invalid_utf8_errors_and_cleans_temp() {
    let dir = tempfile::tempdir().unwrap();
    let path = CanonicalPath::resolve(&dir.path().join("note.org")).unwrap();
    let bad = [0xff, 0xfe];
    fs::write(path.as_path(), "base").unwrap();

    let err = compare_and_write_inner(&path, Some(hash_bytes(b"base")), "mine", || {
        fs::write(path.as_path(), bad).unwrap();
    })
    .unwrap_err();

    assert_eq!(err.kind(), ErrorKind::InvalidData);
    assert_eq!(fs::read(path.as_path()).unwrap(), bad);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn create_new_race_with_invalid_utf8_errors_and_leaves_disk_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let path = CanonicalPath::resolve(&dir.path().join("fresh.org")).unwrap();
    let bad = [0xff, 0xfe];

    let err = compare_and_write_inner(&path, None, "mine", || {
        fs::write(path.as_path(), bad).unwrap();
    })
    .unwrap_err();

    assert_eq!(err.kind(), ErrorKind::InvalidData);
    assert_eq!(fs::read(path.as_path()).unwrap(), bad);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}
