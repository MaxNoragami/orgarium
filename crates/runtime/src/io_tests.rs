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
        WriteCheck::Conflict {
            disk_text: Some("external-mid-write".into()),
            disk_hash: Some(hash_bytes(b"external-mid-write")),
        }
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
        WriteCheck::Conflict {
            disk_text: Some("raced".into()),
            disk_hash: Some(hash_bytes(b"raced")),
        }
    );
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "raced");
}
