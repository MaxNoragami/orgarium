//! Every face the page asks for is a face it ships: `style::face` gives each family, weight and slant a bundled face, and GPUI draws it from the bundled bytes, not from a system font of the same name.
mod common;
use gpui::{Font, FontStyle, FontWeight, font, px};
use note_page::style::{self, BUNDLED, MONO, SANS, SERIF};

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}

fn i16_at(b: &[u8], at: usize) -> i16 {
    i16::from_be_bytes([b[at], b[at + 1]])
}

/// Where table `tag` starts in an OpenType file.
fn table(b: &[u8], tag: &[u8; 4]) -> usize {
    (0..u16_at(b, 4) as usize)
        .map(|n| 12 + 16 * n)
        .find(|&r| &b[r..r + 4] == tag)
        .map(|r| u32::from_be_bytes([b[r + 8], b[r + 9], b[r + 10], b[r + 11]]) as usize)
        .expect("table")
}

/// A shipped face as its tables describe it.
#[derive(Debug, PartialEq)]
struct Face {
    family: String,
    weight: u16,
    italic: bool,
    units_per_em: u16,
    /// Ascender and descender from `hhea`, x and cap height from `OS/2`, in font units.
    metrics: [i16; 4],
}

/// The family, as Windows names it (typographic family first), weight, slant and metrics of a font file.
fn face_of(b: &[u8]) -> Face {
    let name = table(b, b"name");
    let strings = name + u16_at(b, name + 4) as usize;
    let records = (0..u16_at(b, name + 2) as usize).map(|n| name + 6 + 12 * n);
    let named = |id: u16| {
        let mut found = records
            .clone()
            .filter(|&r| u16_at(b, r) == 3 && u16_at(b, r + 6) == id);
        found.next().map(|r| {
            let at = strings + u16_at(b, r + 10) as usize;
            let units: Vec<u16> = (0..u16_at(b, r + 8) as usize / 2)
                .map(|k| u16_at(b, at + 2 * k))
                .collect();
            String::from_utf16_lossy(&units)
        })
    };
    let (os2, head, hhea) = (table(b, b"OS/2"), table(b, b"head"), table(b, b"hhea"));
    Face {
        family: named(16).or_else(|| named(1)).expect("a family name"),
        weight: u16_at(b, os2 + 4),
        italic: u16_at(b, os2 + 62) & 1 == 1,
        units_per_em: u16_at(b, head + 18),
        metrics: [
            i16_at(b, hhea + 4),
            i16_at(b, hhea + 6),
            i16_at(b, os2 + 86),
            i16_at(b, os2 + 88),
        ],
    }
}

fn shipped() -> Vec<Face> {
    note_page::FONTS.iter().map(|b| face_of(b)).collect()
}

#[test]
fn every_family_weight_and_slant_the_page_asks_for_is_a_shipped_face() {
    let faces = shipped();
    for family in [SERIF, MONO, SANS] {
        for w in (100..=900).step_by(100) {
            for italic in [false, true] {
                let f = style::face(family, FontWeight(w as f32), italic);
                let want = (family, f.weight.0 as u16, f.style == FontStyle::Italic);
                let found = faces
                    .iter()
                    .any(|s| (s.family.as_str(), s.weight, s.italic) == want);
                assert!(
                    found,
                    "{family} {w} italic {italic} asks for {want:?}, which is not shipped"
                );
            }
        }
    }
    for (family, weights, italics) in BUNDLED {
        let f = style::face(family, FontWeight(400.), true);
        assert_eq!(f.style == FontStyle::Italic, *italics, "{family} italics");
        for w in *weights {
            let f = style::face(family, FontWeight(f32::from(*w)), false);
            assert_eq!(f.weight.0 as u16, *w, "{family} ships {w}");
        }
    }
}

#[test]
fn the_page_registers_every_font_file_it_ships_with_its_license() {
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
        let stem = f.file_stem().unwrap().to_string_lossy();
        let license = format!("{}-LICENSE", stem.split('-').next().unwrap());
        assert!(
            std::path::Path::new(dir).join(&license).exists(),
            "{license} ships"
        );
    }
    assert_eq!(files.len(), note_page::FONTS.len());
}

#[test]
fn gpui_draws_each_shipped_face_from_the_bundled_bytes() {
    let cx = common::app();
    cx.update(note_page::init);
    for s in shipped() {
        let family: &'static str = [SERIF, MONO, SANS]
            .into_iter()
            .find(|f| *f == s.family)
            .unwrap();
        let slant = if s.italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        };
        let f = Font {
            weight: FontWeight(f32::from(s.weight)),
            style: slant,
            ..font(family)
        };
        let (units, drawn) = cx.update(|cx| {
            let ts = cx.text_system();
            let id = ts.resolve_font(&f);
            let units = ts.units_per_em(id);
            let u = px(units as f32);
            let m = [
                ts.ascent(id, u),
                ts.descent(id, u),
                ts.x_height(id, u),
                ts.cap_height(id, u),
            ];
            (units, m.map(|v| f32::from(v).round() as i16))
        });
        assert_eq!(units, u32::from(s.units_per_em), "{s:?}");
        assert_eq!(drawn, s.metrics, "{s:?} is drawn from its own bytes");
    }
}

#[test]
fn the_x_heights_the_page_sizes_code_by_are_the_shipped_faces_own() {
    for s in shipped().iter().filter(|s| s.weight == 400 && !s.italic) {
        let family = [SERIF, MONO, SANS]
            .into_iter()
            .find(|f| *f == s.family)
            .unwrap();
        let x = f32::from(s.metrics[2]) / f32::from(s.units_per_em);
        assert_eq!(style::x_height(family), x, "{family}");
    }
}
