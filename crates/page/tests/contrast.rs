//! WCAG contrast of the page's colors: text 4.5:1 on what it sits on,
//! and 3:1 for the focus ring and for what marks a chosen item. Borders
//! at rest are quiet and need no 3:1.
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

/// The grounds page text sits on: paper, a setting under the pointer, a quote's card and one inside it, code, chip and a selection.
fn grounds() -> Vec<(&'static str, Rgba)> {
    vec![
        ("paper", solid(style::paper())),
        ("hovered setting", solid(style::hover())),
        ("quote", solid(style::quote_bg())),
        (
            "quote in a quote",
            over(style::quote_bg(), Hsla::from(solid(style::quote_bg()))),
        ),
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
        check(format!("{name} on a picked range"), fg, picked_day());
    }
    check(
        "paper on accent".into(),
        style::paper(),
        solid(style::accent()),
    );
    let other = ui_kit::calendar::other_month(&style::palette());
    for (ground, bg) in [
        ("card", solid(style::paper())),
        ("range", picked_day()),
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

/// The calendar's picked day: the band's tint, made opaque on the card.
fn picked_day() -> Rgba {
    over(style::accent().opacity(0.12), style::paper())
}

#[test]
fn the_focus_ring_and_chosen_marks_meet_three_to_one() {
    let mut fails = Vec::new();
    let mut check = |name: String, fg: Hsla, bg: Rgba| {
        let c = contrast(fg, bg);
        if c < 3. {
            fails.push(format!("{name}: {c:.2}"));
        }
    };
    let (chosen_fg, chosen_bg) = chips::chosen();
    for (ground, bg) in [
        ("paper", solid(style::paper())),
        ("a segmented track or hover", solid(style::chip())),
        ("the picked day", picked_day()),
        ("a chosen segment", solid(chosen_bg)),
    ] {
        check(format!("focus ring on {ground}"), style::ring(), bg);
    }
    check("checkbox".into(), style::muted(), solid(style::paper()));
    check("chosen option".into(), chosen_fg, solid(chosen_bg));
    check("picked day".into(), style::accent(), picked_day());
    for (name, (fg, bg)) in tints() {
        check(format!("{name}'s check in the menu"), fg, solid(bg));
        check(format!("keyboard ring on {name}"), style::ring(), solid(bg));
    }
    check("picked day's dot".into(), style::accent(), picked_day());
    assert!(fails.is_empty(), "below 3:1: {fails:#?}");
}

#[test]
fn a_chosen_fill_is_darker_than_the_paper_and_the_text_on_it_reads() {
    let paper = luminance(solid(style::paper()));
    let (fg, bg) = chips::chosen();
    for (name, fill) in [("chosen", solid(bg)), ("picked day", picked_day())] {
        assert!(
            luminance(fill) < paper,
            "{name} is no darker than the paper"
        );
    }
    assert!(contrast(fg, solid(bg)) >= 4.5);
    assert!(contrast(style::accent(), picked_day()) >= 4.5);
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
