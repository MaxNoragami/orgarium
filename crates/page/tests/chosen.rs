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
    // Focus elsewhere: the mark does not depend on the calendar's focus.
    cx.update(|w, cx| w.focus_next(cx));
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
