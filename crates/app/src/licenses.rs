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
#[path = "licenses_tests.rs"]
mod tests;
