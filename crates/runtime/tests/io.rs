use runtime::{CanonicalPath, DiskState, compare_and_write, hash_bytes, read_existing, read_note};
use std::fs;
use std::io::ErrorKind;
use std::sync::Arc;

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

#[test]
fn missing_base_uses_no_replace_semantics_when_file_already_exists() {
    let dir = tempfile::tempdir().unwrap();
    let path = CanonicalPath::resolve(&dir.path().join("new.org")).unwrap();
    fs::write(path.as_path(), "created externally").unwrap();

    let res = compare_and_write(&path, None, "mine").unwrap();
    assert_eq!(
        res,
        Err(DiskState::Present {
            text: Arc::from("created externally"),
            hash: hash_bytes(b"created externally"),
        })
    );
    assert_eq!(
        fs::read_to_string(path.as_path()).unwrap(),
        "created externally"
    );
}

#[cfg(unix)]
#[test]
fn save_preserves_unix_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = CanonicalPath::resolve(&dir.path().join("secret.org")).unwrap();
    fs::write(path.as_path(), "v1").unwrap();
    fs::set_permissions(path.as_path(), fs::Permissions::from_mode(0o600)).unwrap();

    let res = compare_and_write(&path, Some(hash_bytes(b"v1")), "v2").unwrap();
    assert!(res.is_ok());
    let mode = fs::metadata(path.as_path()).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "compare_and_write must preserve file mode");

    runtime::atomic_write(path.as_path(), b"v3").unwrap();
    let mode2 = fs::metadata(path.as_path()).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode2, 0o600, "atomic_write must preserve file mode");
}

#[test]
fn exclusive_temp_creation_retries_past_existing_temp_files() {
    let dir = tempfile::tempdir().unwrap();
    let pid = std::process::id();
    for seq in 1..20 {
        fs::write(
            dir.path().join(format!(".orgarium.{pid}.{seq}.tmp")),
            "busy",
        )
        .unwrap();
    }
    let path = CanonicalPath::resolve(&dir.path().join("note.org")).unwrap();
    let res = compare_and_write(&path, None, "hello").unwrap();
    assert!(res.is_ok());
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "hello");
    assert_eq!(
        fs::read_to_string(dir.path().join(format!(".orgarium.{pid}.1.tmp"))).unwrap(),
        "busy"
    );
}

#[test]
fn invalid_utf8_fails_consistently_across_reads_and_writes() {
    let dir = tempfile::tempdir().unwrap();
    let path = CanonicalPath::resolve(&dir.path().join("bad.org")).unwrap();
    let bad = [0xff, 0xfe, 0x00];
    fs::write(path.as_path(), bad).unwrap();

    let existing_err = read_existing(&path).unwrap_err();
    let note_err = read_note(&path).unwrap_err();
    let update_err = compare_and_write(&path, Some(hash_bytes(b"v1")), "mine").unwrap_err();
    let create_err = compare_and_write(&path, None, "mine").unwrap_err();

    for err in [&existing_err, &note_err, &update_err, &create_err] {
        assert_eq!(err.kind(), ErrorKind::InvalidData);
    }
    assert_eq!(fs::read(path.as_path()).unwrap(), bad);
}
