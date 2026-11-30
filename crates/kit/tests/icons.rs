//! The bundled icons: each one loads and draws, each file in icons/ is
//! one the kit names, and the license ships beside them.
use gpui::SvgRenderer;
use std::{collections::BTreeSet, sync::Arc};
use ui_kit::{Icon, icon::is_glyph};

#[test]
fn every_icon_loads_and_draws_something() {
    let svg = SvgRenderer::new(Arc::new(()));
    for icon in Icon::ALL {
        let image = svg
            .render_single_frame(icon.bytes(), 1.)
            .unwrap_or_else(|e| panic!("{icon:?} does not load: {e}"));
        let pixels = image.as_bytes(0).expect("one frame");
        assert!(
            pixels.iter().skip(3).step_by(4).any(|alpha| *alpha > 0),
            "{icon:?} draws nothing"
        );
    }
}

#[test]
fn every_icon_file_is_named_and_licensed() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/icons");
    let files: BTreeSet<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    let svgs = files.iter().filter(|f| f.ends_with(".svg")).count();
    assert_eq!(
        svgs,
        Icon::ALL.len(),
        "icons/ holds icons the kit does not name: {files:?}"
    );
    let license = std::fs::read_to_string(format!("{dir}/LICENSE-LUCIDE")).unwrap();
    assert!(license.contains("ISC License"), "{license}");
}

#[test]
fn glyphs_used_as_icons_are_told_from_labels() {
    for glyph in [
        "▾",
        "‹",
        "›",
        "×",
        "▸",
        "✓",
        "↗",
        "✎",
        "⊘",
        "□",
        "–",
        "+",
        "↻ Weekly",
        "+ Add end",
        "Type  ▾",
    ] {
        assert!(is_glyph(glyph), "{glyph:?}");
    }
    for label in [
        "Done",
        "Add end date",
        "Weekly",
        "09:00",
        "1d",
        "4 Jul 2025",
        "A",
        "No state",
        "2 × 3",
        "Mon → Tue",
    ] {
        assert!(!is_glyph(label), "{label:?}");
    }
}
