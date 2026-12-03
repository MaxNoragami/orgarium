use runtime::{decode_path, encode_path};
use std::path::{Path, PathBuf};

#[test]
fn decode_path_rejects_non_hex_escapes() {
    assert_eq!(decode_path("/tmp/%+A.org"), None);
    assert_eq!(decode_path("/tmp/%+0.org"), None);
    assert_eq!(decode_path("/tmp/%-1.org"), None);
    assert_eq!(decode_path("/tmp/% 1.org"), None);
    assert_eq!(decode_path("/tmp/%2G.org"), None);
    assert_eq!(decode_path("/tmp/%2"), None);
    assert_eq!(decode_path("/tmp/%"), None);
    assert_eq!(decode_path(""), None);
}

#[test]
fn encode_decode_path_round_trips_special_and_arbitrary_bytes() {
    let cases = [
        "/tmp/plain.org",
        "/tmp/with space.org",
        "/tmp/line1\nline2\r\ttab.org",
        "/tmp/100%_done_%20_%+A.org",
        "/tmp/unicode_λβγ_🎉.org",
    ];
    for raw in cases {
        let path = Path::new(raw);
        let enc = encode_path(path);
        assert!(
            enc.bytes().all(|b| (0x21..0x7f).contains(&b)),
            "encoded path must be single-line printable ASCII: {enc:?}"
        );
        assert_eq!(decode_path(&enc), Some(PathBuf::from(path)));
    }

    #[cfg(unix)]
    {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let mut all_bytes = b"/tmp/".to_vec();
        all_bytes.extend(1u8..=255u8);
        let raw_non_utf8: &[&[u8]] = &[
            &all_bytes,
            b"/tmp/raw_\xff\xfe_\x80\x0a\x0d\x09%.org",
            b"/tmp/\x01\x02\x1f\x20\x25\x7f\x80\xff",
        ];
        for bytes in raw_non_utf8 {
            let path = Path::new(OsStr::from_bytes(bytes));
            let enc = encode_path(path);
            assert!(
                enc.bytes().all(|b| (0x21..0x7f).contains(&b)),
                "encoded bytes must be single-line printable ASCII: {enc:?}"
            );
            let dec = decode_path(&enc).expect("must decode");
            assert_eq!(dec.as_os_str().as_bytes(), *bytes);
        }
    }
}
