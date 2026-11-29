//! Every face the page names ships in `crates/page/fonts`, at every
//! weight it uses, and the page registers each file, so no named face
//! falls back to a system font.
mod common;
use gpui::{Font, FontWeight, font};
use note_page::style::{MONO, SANS, SERIF};

/// The weights the page sets each family in.
const USED: &[(&str, &[u16])] = &[
    (SERIF, &[400, 700]),
    (MONO, &[400, 700]),
    (SANS, &[400, 500, 600, 700]),
];

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}

/// Where table `tag` starts in an OpenType file.
fn table(b: &[u8], tag: &[u8; 4]) -> usize {
    (0..u16_at(b, 4) as usize)
        .map(|n| 12 + 16 * n)
        .find(|&r| &b[r..r + 4] == tag)
        .map(|r| u32::from_be_bytes([b[r + 8], b[r + 9], b[r + 10], b[r + 11]]) as usize)
        .expect("table")
}

/// A face's family, as Windows names it (typographic family first),
/// and its weight.
fn family_and_weight(b: &[u8]) -> (String, u16) {
    let name = table(b, b"name");
    let strings = name + u16_at(b, name + 4) as usize;
    let records = (0..u16_at(b, name + 2) as usize).map(|n| name + 6 + 12 * n);
    let named = |id: u16| {
        records
            .clone()
            .find(|&r| u16_at(b, r) == 3 && u16_at(b, r + 6) == id)
            .map(|r| {
                let at = strings + u16_at(b, r + 10) as usize;
                let units: Vec<u16> = (0..u16_at(b, r + 8) as usize / 2)
                    .map(|k| u16_at(b, at + 2 * k))
                    .collect();
                String::from_utf16_lossy(&units)
            })
    };
    let family = named(16).or_else(|| named(1)).expect("a family name");
    (family, u16_at(b, table(b, b"OS/2") + 4))
}

#[test]
fn every_named_family_ships_at_every_weight_it_is_used_in() {
    let shipped: Vec<(String, u16)> = note_page::FONTS
        .iter()
        .map(|b| family_and_weight(b))
        .collect();
    for (family, weights) in USED {
        for w in *weights {
            let face = (family.to_string(), *w);
            assert!(
                shipped.contains(&face),
                "{face:?} is not bundled: {shipped:?}"
            );
        }
    }
}

#[test]
fn the_page_registers_every_font_file_it_ships() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/fonts");
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "ttf" || e == "otf"))
        .collect();
    files.sort();
    for f in &files {
        let bytes = std::fs::read(f).unwrap();
        assert!(
            note_page::FONTS.contains(&bytes.as_slice()),
            "{f:?} is not registered"
        );
        let license = format!("{}-LICENSE", family_file(f));
        assert!(
            std::path::Path::new(dir).join(&license).exists(),
            "{license} ships"
        );
    }
    assert_eq!(files.len(), note_page::FONTS.len());
}

/// `ETbb` for `ETbb-Regular.otf`.
fn family_file(f: &std::path::Path) -> String {
    let stem = f.file_stem().unwrap().to_string_lossy();
    stem.split('-').next().unwrap().to_owned()
}

#[test]
fn every_named_face_resolves_to_its_own_face_once_the_page_is_set_up() {
    let mut cx = common::app();
    cx.update(note_page::init);
    let id =
        |f: &Font, cx: &mut gpui::TestAppContext| cx.update(|cx| cx.text_system().resolve_font(f));
    let fallback = id(&font("No Such Family"), &mut cx);
    for (family, weights) in USED {
        let ids: Vec<_> = weights
            .iter()
            .map(|w| {
                let f = Font {
                    weight: FontWeight(*w as f32),
                    ..font(*family)
                };
                id(&f, &mut cx)
            })
            .collect();
        assert!(!ids.contains(&fallback), "{family} falls back");
        let mut distinct = ids.clone();
        distinct.dedup();
        assert_eq!(
            distinct, ids,
            "{family}: a face of its own for each of {weights:?}"
        );
    }
}
