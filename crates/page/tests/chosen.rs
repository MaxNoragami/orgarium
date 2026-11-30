//! Chosen items share one look, a picked day shows one mark that range
//! days and today lack, and the band runs unbroken between its ends
//! (docs/rendering.org).
mod common;
use chrono::{Days, NaiveDate};
use common::pick::*;
use common::{app, drawn_band, drawn_marks, marks_on};
use gpui::Modifiers;
use note_page::style;
use ui_kit::probe::{Mark, Why};

fn chosen(cx: &mut gpui::VisualTestContext, name: &str) -> Mark {
    let marks = marks_on(cx, name);
    let found = marks.iter().find(|m| m.why == Why::Chosen).cloned();
    found.unwrap_or_else(|| panic!("{name} is not drawn chosen: {marks:?}"))
}

fn day(d: NaiveDate) -> String {
    d.format("%Y-%m-%d %a").to_string()
}

#[test]
fn every_chosen_item_has_the_one_look_lifted_without_a_border() {
    let mut cx = app();
    let note = "* TODO Pack\nTrip <2026-11-20 Fri> here\n\nText\n";
    let (view, cx) = open_on(&mut cx, note);
    let mut seen = vec![("tab", chosen(cx, "picker-date"))];
    seen.push(("dropdown", chosen(cx, "kind")));
    seen.push(("picked day", chosen(cx, "day-2026-11-20")));
    click(cx, "kind");
    seen.push(("dropdown row", chosen(cx, "kind-active")));
    click(cx, "kind-active");
    click(cx, "picker-repeat");
    seen.push(("segment", chosen(cx, "repeat-Off")));
    cx.simulate_keystrokes("escape");
    view.update(cx, |v, cx| v.set_caret(note.len(), cx));
    let chip = view
        .read_with(cx, |v, _| v.chip_point(0, 0))
        .expect("the state chip");
    cx.simulate_click(chip, Modifiers::none());
    seen.push(("menu row", chosen(cx, "menu-TODO")));
    let pal = style::palette();
    for (what, m) in &seen {
        assert_eq!(m.shadow, ui_kit::look::raise(&pal), "{what}'s lift");
        assert!(!m.border, "{what} has a border");
    }
    // The untinted choices share the fill and the text too.
    let plain: Vec<_> = seen
        .iter()
        .filter(|(w, _)| ["tab", "dropdown", "dropdown row", "segment"].contains(w))
        .map(|(w, m)| (*w, m.color, m.text))
        .collect();
    for (what, fill, text) in &plain {
        assert_eq!((*fill, *text), (pal.chosen.1, Some(pal.chosen.0)), "{what}");
    }
}

#[test]
fn a_picked_day_has_one_mark_that_range_days_and_today_lack() {
    let today = chrono::Local::now().date_naive();
    let (a, b) = (today + Days::new(1), today + Days::new(4));
    let org = format!("Trip <{}>--<{}> here\n", day(a), day(b));
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, &org);
    // Focus elsewhere with a click: the mark does not depend on the calendar's focus.
    click(cx, "edit-start");
    for d in [a, b] {
        let marks = marks_on(cx, &format!("day-{d}"));
        assert!(
            marks.len() == 1 && marks[0].why == Why::Chosen,
            "{d}: {marks:?}"
        );
    }
    for d in [today, a + Days::new(1)] {
        assert!(
            marks_on(cx, &format!("day-{d}")).is_empty(),
            "{d} is marked"
        );
    }
}

#[test]
fn the_band_runs_unbroken_from_end_to_end_across_weeks() {
    // Thu 3 to Thu 17 December 2026: three weeks of band.
    let org = "Trip <2026-12-03 Thu>--<2026-12-17 Thu> here\n";
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, org);
    let bars = drawn_band(cx);
    assert_eq!(bars.len(), 3, "one bar a week: {bars:?}");
    let band = ui_kit::calendar::shades(&style::palette()).band;
    assert!(bars.iter().all(|b| b.color == band), "{bars:?}");
    let first = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
    let days: Vec<_> = (0..15).map(|n| first + Days::new(n)).collect();
    let center = |cx: &mut gpui::VisualTestContext, d: &NaiveDate| {
        bounds(cx, &format!("day-{d}"))
            .unwrap_or_else(|| panic!("{d} is drawn"))
            .center()
    };
    for pair in days.windows(2) {
        let (p, q) = (center(cx, &pair[0]), center(cx, &pair[1]));
        if p.y != q.y {
            continue;
        }
        // One bar covers both days and everything between their centres.
        let covered = bars
            .iter()
            .map(|b| b.bounds)
            .any(|b| b.left() <= p.x && q.x <= b.right() && b.top() < p.y && p.y < b.bottom());
        assert!(
            covered,
            "a gap between {} and {}: {bars:?}",
            pair[0], pair[1]
        );
    }
    let marks = drawn_marks(cx);
    for d in &days[1..14] {
        let name = format!("day-{d}");
        assert!(
            marks
                .iter()
                .all(|(n, m)| *n != name || m.why != Why::Chosen),
            "{d} inside the band is drawn as an end"
        );
    }
}

#[test]
fn the_pointer_over_the_chosen_month_keeps_it_chosen_and_readable() {
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, "Trip <2026-11-20 Fri> here\n");
    click(cx, "calendar-month");
    let at = center(cx, "month-11");
    cx.simulate_mouse_move(at, None, Modifiers::none());
    let m = chosen(cx, "month-11");
    assert!(m.hover.is_none_or(|h| h == m.color), "{m:?}");
}

/// Round corners as `[top left, top right, bottom right, bottom left]`.
fn round(corners: [f32; 4]) -> [bool; 4] {
    corners.map(|r| r >= ui_kit::calendar::DOT / 2. - 0.01)
}

const LEFT: [bool; 4] = [true, false, false, true];
const RIGHT: [bool; 4] = [false, true, true, false];
const ALL: [bool; 4] = [true; 4];

#[test]
fn a_range_ends_in_caps_that_face_the_band_and_a_lone_day_is_a_circle() {
    // Sun 6 ends one week and Tue 8 is in the next: the band wraps.
    for (org, start, end, a, b) in [
        (
            "Trip <2026-12-03 Thu>--<2026-12-09 Wed> here\n",
            "2026-12-03",
            "2026-12-09",
            LEFT,
            RIGHT,
        ),
        (
            "Trip <2026-12-06 Sun>--<2026-12-08 Tue> here\n",
            "2026-12-06",
            "2026-12-08",
            LEFT,
            RIGHT,
        ),
        (
            "Trip <2026-12-10 Thu>--<2026-12-10 Thu> here\n",
            "2026-12-10",
            "2026-12-10",
            ALL,
            ALL,
        ),
        (
            "Trip <2026-12-10 Thu> here\n",
            "2026-12-10",
            "2026-12-10",
            ALL,
            ALL,
        ),
    ] {
        let mut cx = app();
        let (_, cx) = open_on(&mut cx, org);
        assert_eq!(
            round(chosen(cx, &format!("day-{start}")).corners),
            a,
            "{org}"
        );
        assert_eq!(round(chosen(cx, &format!("day-{end}")).corners), b, "{org}");
    }
}

#[test]
fn a_band_that_wraps_runs_flat_off_the_week_edge_and_rounds_at_its_ends() {
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, "Trip <2026-12-06 Sun>--<2026-12-08 Tue> here\n");
    let mut bars = drawn_band(cx);
    bars.sort_by(|x, y| x.bounds.top().partial_cmp(&y.bounds.top()).unwrap());
    let shapes: Vec<_> = bars.iter().map(|b| round(b.corners)).collect();
    assert_eq!(shapes, vec![LEFT, RIGHT], "{bars:?}");
}

#[test]
fn the_cursor_on_a_range_end_darkens_its_cap() {
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, "Trip <2026-12-03 Thu>--<2026-12-09 Wed> here\n");
    for key in ["right", "left"] {
        let k = gpui::Keystroke::parse(key).unwrap();
        cx.simulate_event(gpui::KeyDownEvent {
            keystroke: k.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        cx.simulate_event(gpui::KeyUpEvent { keystroke: k });
    }
    let marks = marks_on(cx, "day-2026-12-03");
    assert_eq!(marks.len(), 1, "{marks:?}");
    assert_eq!(marks[0].why, Why::ChosenCursor);
    assert_eq!(round(marks[0].corners), LEFT);
}

#[test]
fn while_the_keys_pick_an_end_the_previewed_end_shows_the_cursor_in_its_cap() {
    let mut cx = app();
    let (_, cx) = open_on(&mut cx, "Trip <2026-12-03 Thu>--<2026-12-09 Wed> here\n");
    click(cx, "edit-end");
    let k = gpui::Keystroke::parse("right").unwrap();
    cx.simulate_event(gpui::KeyDownEvent {
        keystroke: k.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(gpui::KeyUpEvent { keystroke: k });
    let marks = marks_on(cx, "day-2026-12-10");
    assert_eq!(marks.len(), 1, "{marks:?}");
    assert_eq!(marks[0].why, Why::ChosenCursor);
    assert_eq!(round(marks[0].corners), RIGHT);
    assert_eq!(round(chosen(cx, "day-2026-12-03").corners), LEFT);
}
