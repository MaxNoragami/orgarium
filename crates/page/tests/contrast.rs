//! WCAG contrast of the page's colors: text 4.5:1 on what it sits on,
//! control edges 3:1 where the edge is the only boundary.
mod common;
use gpui::{Hsla, Rgba};
use note_page::{chips, style};

fn channel(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// `fg` laid over `bg` by its alpha.
fn over(fg: Hsla, bg: Hsla) -> Rgba {
    let (f, b) = (Rgba::from(fg), Rgba::from(bg));
    let mix = |x: f32, y: f32| x * f.a + y * (1. - f.a);
    Rgba {
        r: mix(f.r, b.r),
        g: mix(f.g, b.g),
        b: mix(f.b, b.b),
        a: 1.,
    }
}

fn luminance(c: Rgba) -> f32 {
    0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b)
}

fn contrast(fg: Hsla, bg: Rgba) -> f32 {
    let (a, b) = (luminance(over(fg, Hsla::from(bg))), luminance(bg));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn solid(c: Hsla) -> Rgba {
    over(c, style::paper())
}

/// The grounds page text sits on: paper, code, chip and a selection.
fn grounds() -> Vec<(&'static str, Rgba)> {
    vec![
        ("paper", solid(style::paper())),
        ("chip", solid(style::chip())),
        ("code", solid(style::code_bg())),
        ("selection", over(style::selection(), style::paper())),
    ]
}

/// Heading chips and menu choices: their text on their tint, and on the
/// menu's paper and hover.
fn tints() -> Vec<(String, (Hsla, Hsla))> {
    let mut out: Vec<(String, (Hsla, Hsla))> = ["TODO", "NEXT", "WAIT"]
        .map(|k| (k.to_owned(), chips::todo(k, false)))
        .into_iter()
        .collect();
    out.push(("DONE".into(), chips::todo("DONE", true)));
    out.push(("CANCELLED".into(), chips::todo("CANCELLED", true)));
    for p in ['A', 'B', 'C', 'D'] {
        out.push((
            format!("[#{p}]"),
            chips::priority(org_model::Priority(p as u8)),
        ));
    }
    out.push(("overdue".into(), chips::overdue()));
    out.push(("due today".into(), chips::due_today()));
    out.push(("date".into(), chips::date()));
    out.push(("neutral".into(), chips::neutral()));
    out.push(("setting".into(), chips::setting()));
    out
}

#[test]
fn text_meets_four_and_a_half_to_one() {
    let mut fails = Vec::new();
    let mut check = |name: String, fg: Hsla, bg: Rgba| {
        let c = contrast(fg, bg);
        if c < 4.5 {
            fails.push(format!("{name}: {c:.2}"));
        }
    };
    for (name, fg) in [
        ("ink", style::ink()),
        ("muted", style::muted()),
        ("accent", style::accent()),
    ] {
        for (ground, bg) in grounds() {
            check(format!("{name} on {ground}"), fg, bg);
        }
        let range = over(style::accent().opacity(0.12), style::paper());
        check(format!("{name} on a picked range"), fg, range);
    }
    check(
        "paper on accent".into(),
        style::paper(),
        solid(style::accent()),
    );
    let other = ui_kit::calendar::other_month(&style::palette());
    let range = over(style::accent().opacity(0.12), style::paper());
    for (ground, bg) in [
        ("card", solid(style::paper())),
        ("range", range),
        ("hover", solid(style::chip())),
    ] {
        check(format!("next month's day on {ground}"), other, bg);
    }
    for (name, (fg, bg)) in tints() {
        let (fg2, bg2) = (chips::selected_fg(fg), chips::selected_bg(bg));
        check(format!("{name} selected"), fg2, solid(bg2));
        check(format!("{name} on its tint"), fg, solid(bg));
        check(format!("{name} on the menu"), fg, solid(style::paper()));
        check(
            format!("{name} pointed in the menu"),
            fg,
            solid(style::chip()),
        );
    }
    assert!(fails.is_empty(), "below 4.5:1: {fails:#?}");
}

#[test]
fn control_edges_meet_three_to_one() {
    let paper = solid(style::paper());
    let mut fails = Vec::new();
    for (name, edge) in [
        ("popover and picker card", style::edge()),
        ("checkbox", style::muted()),
        ("calendar range end", style::accent()),
        ("calendar keyboard ring", style::ink().opacity(0.55)),
    ] {
        let c = contrast(edge, paper);
        if c < 3. {
            fails.push(format!("{name}: {c:.2}"));
        }
    }
    assert!(fails.is_empty(), "below 3:1: {fails:#?}");
}

#[test]
fn chips_as_painted_meet_four_and_a_half_to_one_selected_or_not() {
    let note = "* TODO [#A] Pack :travel:\nDEADLINE: <2026-12-04 Fri>\n** DONE [#C] Go :x:\n";
    let mut cx = common::app();
    let (view, cx) = common::open(&mut cx, note);
    view.update(cx, |v, cx| {
        v.record_chips();
        cx.notify();
    });
    let mut fails = Vec::new();
    for keys in ["", "ctrl-a"] {
        if !keys.is_empty() {
            cx.simulate_keystrokes(keys);
        }
        cx.run_until_parked();
        let painted = view.read_with(cx, |v, _| v.chips_painted().to_vec());
        assert!(painted.len() >= 4, "{painted:?}");
        for (label, fg, bg) in painted {
            let c = contrast(fg, solid(bg));
            if c < 4.5 {
                fails.push(format!("{label} ({keys}): {c:.2}"));
            }
        }
    }
    assert!(fails.is_empty(), "below 4.5:1: {fails:#?}");
}
