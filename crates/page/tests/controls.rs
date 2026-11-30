//! Page and app code build no clickable element of their own: clicks,
//! pointer cursors, mouse handlers and tooltips come from kit components
//! (`crates/kit`). The rule and the allowlist are in docs/rendering.md.
use std::path::{Path, PathBuf};

/// Source text that makes an element clickable without the kit, and why.
const BANNED: [(&str, &str); 9] = [
    (
        "StatefulInteractiveElement",
        "gives elements on_click, tooltip and active styles",
    ),
    ("prelude::*", "brings in StatefulInteractiveElement"),
    ("cursor_pointer", "a pointer cursor on a hand-made control"),
    ("PointingHand", "a pointer cursor on a hand-made control"),
    (".on_mouse_down(", "a hand-made press handler"),
    (".on_mouse_up(", "a hand-made release handler"),
    (".on_any_mouse_down(", "a hand-made press handler"),
    (".on_mouse_down_out(", "a hand-made outside-press handler"),
    ("on_mouse_event", "raw mouse input"),
];

/// Files that may use a banned pattern: the text surface, whose clicks
/// land on text offsets and widgets, and the window frame, which moves and
/// resizes the window (docs/rendering.md).
const ALLOWED: [(&str, &str); 3] = [
    ("page/src/element.rs", "on_mouse_event"),
    ("page/src/text/element.rs", "on_mouse_event"),
    ("app/src/shell.rs", ".on_mouse_down("),
];

/// The banned patterns in `src`, a file at `path` under `crates/`.
fn offences(path: &str, src: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (n, line) in src.lines().enumerate() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        for (pattern, why) in BANNED {
            let allowed = ALLOWED.iter().any(|&(f, p)| f == path && p == pattern);
            if line.contains(pattern) && !allowed {
                found.push(format!("{path}:{}: `{pattern}`: {why}", n + 1));
            }
        }
    }
    found
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn page_code_builds_no_clickable_element_of_its_own() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    sources(&root.join("page/src"), &mut files);
    sources(&root.join("app/src"), &mut files);
    assert!(files.len() > 10, "found the page's sources");
    let mut found = Vec::new();
    for file in files {
        let rel = file.strip_prefix(&root).unwrap().to_string_lossy();
        let rel = rel.replace('\\', "/");
        found.extend(offences(&rel, &std::fs::read_to_string(&file).unwrap()));
    }
    assert!(
        found.is_empty(),
        "use a kit component (ui_kit::Button, Segmented, Dropdown, menu::choice):\n{}",
        found.join("\n")
    );
}

#[test]
fn a_hand_made_button_is_caught() {
    let src = "use gpui::prelude::*;\n\
               div().id(\"x\").cursor_pointer().on_mouse_down(Left, f)\n\
               // cursor_pointer in a comment is fine\n";
    let found = offences("page/src/view.rs", src);
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found[0].starts_with("page/src/view.rs:1:"));
    let raw = "window.on_mouse_event(f)";
    assert!(offences("page/src/element.rs", raw).is_empty());
    assert_eq!(offences("page/src/view.rs", raw).len(), 1);
}

/// Files whose text may hold such characters, and why: date pills are
/// text in the page, not controls (a known gap in docs/roadmap.org), and
/// the kit's icon module names the characters it catches.
const GLYPHS_ALLOWED: [&str; 2] = ["page/src/dates.rs", "kit/src/icon.rs"];

/// String literals in `src` holding an arrow, shape or sign, or starting with `+ `; the probes catch a lone mark on a drawn button.
fn glyphs(path: &str, src: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (n, line) in src.lines().enumerate() {
        if line.trim_start().starts_with("//") || GLYPHS_ALLOWED.contains(&path) {
            continue;
        }
        for literal in line.split('"').skip(1).step_by(2) {
            if ui_kit::icon::has_symbol(literal) || literal.starts_with("+ ") {
                found.push(format!("{path}:{}: {literal:?}", n + 1));
            }
        }
    }
    found
}

#[test]
fn no_control_shows_a_character_as_an_icon() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for dir in ["kit/src", "page/src", "app/src"] {
        sources(&root.join(dir), &mut files);
    }
    let mut found = Vec::new();
    for file in files {
        let rel = file.strip_prefix(&root).unwrap().to_string_lossy();
        let rel = rel.replace('\\', "/");
        found.extend(glyphs(&rel, &std::fs::read_to_string(&file).unwrap()));
    }
    assert!(
        found.is_empty(),
        "draw a ui_kit::Icon instead:\n{}",
        found.join("\n")
    );
}

#[test]
fn a_glyph_label_is_caught() {
    let src =
        "Button::new(\"x\", \"×\", p)\nformat!(\"{shown}  ▾\")\n// \"‹\" in a comment is fine\n";
    assert_eq!(glyphs("page/src/view.rs", src).len(), 2);
    assert!(glyphs("page/src/dates.rs", "\"↻ {every}\"").is_empty());
}
