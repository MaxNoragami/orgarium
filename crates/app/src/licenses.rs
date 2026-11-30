//! The licenses and notices of the app and of everything bundled into it, printed by `orgarium --licenses`.

/// Each bundled license or notice: what it covers, and its full text.
pub const LICENSES: [(&str, &str); 8] = [
    (
        "Orgarium: GNU General Public License v3",
        include_str!("../../../LICENSE"),
    ),
    ("ui-kit: notice", include_str!("../../kit/NOTICE")),
    (
        "ui-kit, from GPUI Kit: Apache License 2.0",
        include_str!("../../kit/LICENSE-APACHE"),
    ),
    ("note-page: notice", include_str!("../../page/src/NOTICE")),
    (
        "Icons: Lucide (ISC) and Feather (MIT)",
        include_str!("../../kit/icons/LICENSE-LUCIDE"),
    ),
    ("Font: ETbb", include_str!("../../page/fonts/ETbb-LICENSE")),
    (
        "Font: IBM Plex Mono",
        include_str!("../../page/fonts/IBMPlexMono-LICENSE"),
    ),
    (
        "Font: Noto Sans",
        include_str!("../../page/fonts/NotoSans-LICENSE"),
    ),
];

/// Every license and notice, one after another, each under a heading.
pub fn text() -> String {
    LICENSES
        .iter()
        .map(|(name, body)| format!("==== {name} ====\n\n{body}\n"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    /// License and notice files in the sources, outside build output.
    fn files(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.is_dir() {
                if name != "target" && !name.starts_with('.') {
                    files(&path, out);
                }
            } else if name.contains("LICENSE") || name == "NOTICE" {
                out.push(path);
            }
        }
    }

    #[test]
    fn every_license_and_notice_in_the_sources_ships_in_full() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut found = Vec::new();
        files(&root, &mut found);
        assert!(found.len() >= 8, "found the license files: {found:?}");
        let text = super::text();
        for file in found {
            let body = std::fs::read_to_string(&file).unwrap();
            assert!(
                text.contains(body.trim()),
                "{} is not in `orgarium --licenses`",
                file.display()
            );
        }
    }

    #[test]
    fn the_flag_prints_them() {
        assert_eq!(
            crate::command(&["--licenses".into()]),
            Some(crate::Command::Licenses)
        );
    }
}
