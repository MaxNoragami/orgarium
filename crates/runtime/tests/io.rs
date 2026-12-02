use runtime::{CanonicalPath, WriteCheck, atomic_write, compare_and_write, hash_bytes};
use std::fs;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn sha256_matches_nist_known_vectors() {
    assert_eq!(
        hex(hash_bytes(b"").as_bytes()),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        hex(hash_bytes(b"abc").as_bytes()),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn missing_base_uses_no_replace_semantics_when_file_already_exists() {
    let dir = tempfile::tempdir().unwrap();
    let path = CanonicalPath::resolve(&dir.path().join("new.org")).unwrap();
    fs::write(path.as_path(), "created externally").unwrap();

    let res = compare_and_write(&path, None, "mine").unwrap();
    assert_eq!(
        res,
        WriteCheck::Conflict {
            disk_text: Some("created externally".into()),
            disk_hash: Some(hash_bytes(b"created externally")),
        }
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
    assert!(matches!(res, WriteCheck::Written(_)));
    let mode = fs::metadata(path.as_path()).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "compare_and_write must preserve file mode");

    atomic_write(path.as_path(), b"v3").unwrap();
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
    assert!(matches!(res, WriteCheck::Written(_)));
    assert_eq!(fs::read_to_string(path.as_path()).unwrap(), "hello");
    // Pre-existing sentinel temp files were NOT overwritten.
    assert_eq!(
        fs::read_to_string(dir.path().join(format!(".orgarium.{pid}.1.tmp"))).unwrap(),
        "busy"
    );
}
