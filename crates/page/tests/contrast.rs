//! WCAG contrast of the page's colors: text 4.5:1 on what it sits on,
//! chosen and keyboard fills included, and 3:1 for the thin focus ring.
//! Borders at rest are quiet and need no 3:1. The marks as painted are
//! checked in `focus.rs` and `chosen.rs`.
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

/// The selection as painted over a quote's card inside `shade` others.
fn on_quote(shade: usize) -> Rgba {
    let fill = style::quote_fill(shade);
    over(style::selection_over(fill), fill)
}

/// The grounds page text sits on: paper, a setting under the pointer, a quote's card and one inside it, code, chip and a selection.
fn grounds() -> Vec<(&'static str, Rgba)> {
    vec![
        ("paper", solid(style::paper())),
        ("hovered setting", solid(style::hover())),
        ("quote", solid(style::quote_fill(0))),
        ("quote in a quote", solid(style::quote_fill(1))),
        ("quote three deep", solid(style::quote_fill(2))),
        ("quote seven deep", solid(style::quote_fill(6))),
        ("selection on a quote", on_quote(0)),
        ("selection on a quote in a quote", on_quote(1)),
        ("selection on a deep quote", on_quote(6)),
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
    let pal = style::palette();
    let shade = ui_kit::calendar::shades(&pal);
    check(
        "a picked day's number".into(),
        pal.on_accent,
        solid(shade.picked),
    );
    check(
        "the calendar cursor's number".into(),
        style::ink(),
        solid(shade.cursor),
    );
    let hover = ui_kit::look::hover(&pal);
    for (ground, bg) in [
        ("paper", style::paper()),
        ("a segmented track", style::chip()),
        ("a picked range", shade.band),
    ] {
        let under = Rgba::from(ui_kit::solid(hover, bg));
        check(
            format!("ink on the hover over {ground}"),
            style::ink(),
            under,
        );
    }
    // Muted text sits on the hover only in a menu or a list, on the paper.
    let under = Rgba::from(ui_kit::solid(hover, style::paper()));
    check("muted on the hover".into(), style::muted(), under);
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
        check(format!("{name} inverted tail"), style::paper(), solid(fg));
        check(format!("{name} on the menu"), fg, solid(style::paper()));
        check(
            format!("{name} pointed in the menu"),
            fg,
            solid(style::chip()),
        );
    }
    assert!(fails.is_empty(), "below 4.5:1: {fails:#?}");
}

/// The calendar's band: its tint, made opaque on the card.
fn picked_day() -> Rgba {
    over(style::accent().opacity(0.12), style::paper())
}

#[test]
fn the_focus_ring_and_a_checkbox_meet_three_to_one() {
    let mut fails = Vec::new();
    let (_, chosen_bg) = chips::chosen();
    let mut grounds = vec![
        ("paper".to_owned(), solid(style::paper())),
        ("a segmented track".to_owned(), solid(style::chip())),
        ("a chosen segment".to_owned(), solid(chosen_bg)),
    ];
    for (name, (_, bg)) in tints() {
        grounds.push((format!("{name}'s tint"), solid(bg)));
    }
    for (ground, bg) in grounds {
        let c = contrast(style::ring(), bg);
        if c < 3. {
            fails.push(format!("focus ring on {ground}: {c:.2}"));
        }
    }
    let c = contrast(style::muted(), solid(style::paper()));
    if c < 3. {
        fails.push(format!("checkbox: {c:.2}"));
    }
    assert!(fails.is_empty(), "below 3:1: {fails:#?}");
}

#[test]
fn each_fill_of_the_calendar_is_darker_than_the_one_under_it() {
    let pal = style::palette();
    let shade = ui_kit::calendar::shades(&pal);
    let steps = [
        ("paper", style::paper()),
        ("band", shade.band),
        ("cursor", shade.cursor),
        ("picked", shade.picked),
    ];
    // The band's step off the paper is the faintest; each fill above it steps at least as far.
    let least = contrast(shade.band, Rgba::from(style::paper()));
    for w in steps.windows(2) {
        let ((a, under), (b, over_it)) = (w[0], w[1]);
        let c = contrast(over_it, Rgba::from(under));
        assert!(
            luminance(Rgba::from(over_it)) < luminance(Rgba::from(under)) && c >= least,
            "{b} on {a}: {c:.2}"
        );
    }
    let (fg, bg) = chips::chosen();
    assert!(luminance(solid(bg)) < luminance(solid(style::paper())));
    assert!(contrast(fg, solid(bg)) >= 4.5);
}

#[test]
fn the_cursor_on_a_chosen_item_is_its_fill_one_step_darker() {
    let pal = style::palette();
    let mut fills = vec![
        ("chosen".to_owned(), pal.chosen.1),
        (
            "picked day".to_owned(),
            ui_kit::calendar::shades(&pal).picked,
        ),
    ];
    for (name, (_, bg)) in tints() {
        fills.push((name, bg));
    }
    for (name, fill) in fills {
        let deeper = ui_kit::look::deeper(fill, &pal);
        let c = ui_kit::look::contrast(deeper, fill);
        assert!(
            c >= ui_kit::look::DEEPER
                && luminance(Rgba::from(deeper)) < luminance(Rgba::from(fill)),
            "{name}: {c:.2}"
        );
        // A shade of the tint itself, not ink laid over it: hue and
        // saturation hold, so the step does not grey.
        let turn = (deeper.h - fill.h).abs();
        let turn = turn.min(1. - turn);
        let greys = fill.s - deeper.s;
        assert!(
            fill.s < 0.02 || (turn < 0.01 && greys < 0.02),
            "{name} turns from {fill:?} to {deeper:?}"
        );
    }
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
