//! Each notebook's theme reads as well as the warm one: text at 4.5:1 on the paper and on a chip, the ring at 3:1.
use note_page::chips::NOTEBOOK_COLORS;
use note_page::theme::Theme;
use ui_kit::look::contrast;

fn reads(theme: &Theme, name: &str) {
    for (what, text) in [
        ("ink", theme.ink),
        ("muted", theme.muted),
        ("accent", theme.accent),
    ] {
        for (on, ground) in [("paper", theme.paper), ("chip", theme.chip)] {
            let c = contrast(text, ground);
            assert!(c >= 4.5, "{name}: {what} on {on} is {c:.2}:1");
        }
    }
    let ring = ui_kit::solid(theme.accent.opacity(0.8), theme.paper);
    let c = contrast(ring, theme.paper);
    assert!(c >= 3., "{name}: the ring is {c:.2}:1");
    let (fg, bg) = theme.chosen;
    assert!(contrast(fg, bg) >= 4.5, "{name}: a chosen option");
}

#[test]
fn every_notebook_s_theme_reads_as_the_warm_one_does() {
    reads(&Theme::warm(), "warm");
    for (name, hue) in NOTEBOOK_COLORS {
        reads(&Theme::of_hue(hue), name);
    }
}

#[test]
fn a_notebook_s_paper_and_accent_take_its_hue() {
    for (name, hue) in NOTEBOOK_COLORS {
        let t = Theme::of_hue(hue);
        assert_eq!(t.paper.h, hue, "{name}");
        assert_eq!(t.accent.h, hue, "{name}");
        assert!(t.paper.l > 0.97, "{name}: the paper stays light");
    }
}
