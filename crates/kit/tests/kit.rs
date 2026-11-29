use chrono::{NaiveDate, NaiveTime, Weekday};
use gpui::{AppContext, TestAppContext};
use ui_kit::calendar::{CalendarState, CalendarView, Date, Nav, halves, weeks};
use ui_kit::clock::{ClockState, Mode};

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}

#[test]
fn weeks_start_on_the_chosen_day_and_cover_the_month() {
    let nov = weeks(d(2026, 11, 1), Weekday::Mon);
    assert_eq!(nov[0][0], d(2026, 10, 26));
    assert_eq!(nov.last().unwrap()[6], d(2026, 12, 6));
    let sun = weeks(d(2026, 11, 1), Weekday::Sun);
    assert_eq!(sun[0][0], d(2026, 11, 1));
    // March 2026 starts on a Sunday: six weeks from Monday, five from
    // Sunday.
    assert_eq!(weeks(d(2026, 3, 1), Weekday::Mon).len(), 6);
    assert_eq!(weeks(d(2026, 3, 1), Weekday::Sun).len(), 5);
}

#[gpui::test]
fn arrows_move_the_cursor_across_months_and_enter_picks(cx: &mut TestAppContext) {
    let cal = cx.new(|cx| {
        let mut c = CalendarState::new(cx).with_today(d(2026, 11, 26));
        c.set_date(d(2026, 11, 30));
        c
    });
    cal.update(cx, |c, cx| {
        c.nav(Nav::Right, cx);
        assert_eq!((c.cursor(), c.month()), (d(2026, 12, 1), 12));
        c.nav(Nav::Up, cx);
        assert_eq!((c.cursor(), c.month()), (d(2026, 11, 24), 11));
        c.nav(Nav::Home, cx);
        assert_eq!(c.cursor(), d(2026, 11, 23), "Monday");
        c.nav(Nav::End, cx);
        assert_eq!(c.cursor(), d(2026, 11, 29), "Sunday");
        c.nav(Nav::PageDown, cx);
        assert_eq!(c.cursor(), d(2026, 12, 29));
        assert!(c.nav(Nav::Pick, cx));
        assert_eq!(c.date(), Date::Single(Some(d(2026, 12, 29))));
    });
}

#[gpui::test]
fn month_and_year_views_return_to_days(cx: &mut TestAppContext) {
    let cal = cx.new(|cx| CalendarState::new(cx).with_today(d(2026, 11, 26)));
    cal.update(cx, |c, cx| {
        c.set_view(CalendarView::Year);
        c.nav(Nav::Down, cx);
        c.nav(Nav::Pick, cx);
        assert_eq!((c.view(), c.year()), (CalendarView::Month, 2031));
        c.nav(Nav::Home, cx);
        c.nav(Nav::Pick, cx);
        assert_eq!(
            (c.view(), c.year(), c.month()),
            (CalendarView::Day, 2031, 1)
        );
    });
}

#[gpui::test]
fn picking_an_end_previews_the_band_up_to_the_hovered_day(cx: &mut TestAppContext) {
    let cal = cx.new(|cx| {
        let mut c = CalendarState::new(cx).with_today(d(2026, 11, 26));
        c.set_date(d(2026, 11, 20));
        c
    });
    cal.update(cx, |c, cx| {
        assert_eq!(c.band(), None, "one day, no band");
        c.set_span(Some((d(2026, 11, 20), d(2026, 11, 24))));
        assert_eq!(c.band(), Some((d(2026, 11, 20), d(2026, 11, 24))));
        c.set_anchor(Some(d(2026, 11, 20)));
        c.set_limits(Some(d(2026, 11, 21)), Some(d(2026, 12, 10)));
        assert!(c.hover(d(2026, 11, 27), true));
        assert_eq!(c.band(), Some((d(2026, 11, 20), d(2026, 11, 27))));
        assert!(c.hover(d(2026, 12, 12), true));
        assert_eq!(
            c.band(),
            Some((d(2026, 11, 20), d(2026, 11, 24))),
            "a day outside the limits previews nothing"
        );
        assert!(!c.hover(d(2026, 11, 27), false), "left another day");
        assert!(c.hover(d(2026, 12, 12), false));
        assert_eq!(c.hovered(), None);
        assert!(!c.select_date(d(2026, 12, 12)), "outside the limits");
        c.hover(d(2026, 11, 28), true);
        c.nav(Nav::Right, cx);
        assert_eq!(c.hovered(), None, "the keyboard takes over");
        assert_eq!(
            c.band(),
            Some((d(2026, 11, 20), d(2026, 11, 21))),
            "the cursor previews like the mouse"
        );
        c.set_anchor(None);
        assert_eq!(c.band(), Some((d(2026, 11, 20), d(2026, 11, 24))));
    });
}

#[gpui::test]
fn a_range_being_picked_previews_from_its_first_day(cx: &mut TestAppContext) {
    let cal = cx.new(|cx| {
        let mut c = CalendarState::new(cx).with_today(d(2025, 2, 1));
        c.set_date(Date::Range(None, None));
        c
    });
    cal.update(cx, |c, _| {
        c.select_date(d(2025, 2, 10));
        assert_eq!(c.anchor(), Some(d(2025, 2, 10)));
        c.hover(d(2025, 2, 14), true);
        assert_eq!(c.band(), Some((d(2025, 2, 10), d(2025, 2, 14))));
        c.hover(d(2025, 2, 3), true);
        assert_eq!(c.band(), None, "nothing before the start");
        c.select_date(d(2025, 2, 14));
        assert_eq!(c.anchor(), None);
        assert_eq!(c.band(), Some((d(2025, 2, 10), d(2025, 2, 14))));
    });
}

#[test]
fn the_band_stops_at_its_ends_and_at_week_edges() {
    let band = Some((d(2026, 11, 20), d(2026, 11, 24)));
    // Fri 20 in column 4 (from Monday) to Tue 24 in column 1.
    assert_eq!(halves(band, d(2026, 11, 20), 4), (false, true));
    assert_eq!(halves(band, d(2026, 11, 22), 6), (true, true));
    assert_eq!(halves(band, d(2026, 11, 23), 0), (true, true));
    assert_eq!(halves(band, d(2026, 11, 24), 1), (true, false));
    assert_eq!(halves(band, d(2026, 11, 25), 2), (false, false));
    // An end at a week's edge draws no stub past it.
    let edge = Some((d(2026, 11, 22), d(2026, 11, 23)));
    assert_eq!(halves(edge, d(2026, 11, 22), 6), (false, false));
    assert_eq!(halves(edge, d(2026, 11, 23), 0), (false, false));
    let one = Some((d(2026, 11, 22), d(2026, 11, 22)));
    assert_eq!(halves(one, d(2026, 11, 22), 6), (false, false));
}

#[gpui::test]
fn a_range_completes_on_its_second_day(cx: &mut TestAppContext) {
    let cal = cx.new(|cx| {
        let mut c = CalendarState::new(cx);
        c.set_date(Date::Range(None, None));
        c
    });
    cal.update(cx, |c, _| {
        assert!(!c.select_date(d(2025, 2, 10)));
        assert!(c.select_date(d(2025, 2, 12)));
        assert!(c.date().is_in_range(&d(2025, 2, 11)));
        assert!(!c.select_date(d(2025, 2, 1)), "earlier day restarts");
    });
}

#[gpui::test]
fn the_clock_reads_digits_and_steps(cx: &mut TestAppContext) {
    let clock = cx.new(|cx| ClockState::new(NaiveTime::from_hms_opt(9, 0, 0).unwrap(), cx));
    clock.update(cx, |c, cx| {
        for k in [1, 4, 3, 5] {
            c.digit(k, cx);
        }
        assert_eq!(c.time(), NaiveTime::from_hms_opt(14, 35, 0).unwrap());
        assert_eq!(c.mode(), Mode::Minute);
        c.step(-36, cx);
        assert_eq!(
            c.time(),
            NaiveTime::from_hms_opt(14, 59, 0).unwrap(),
            "wraps"
        );
        c.set_mode(Mode::Hour, cx);
        c.digit(7, cx);
        assert_eq!(c.time(), NaiveTime::from_hms_opt(7, 59, 0).unwrap());
        assert_eq!(c.mode(), Mode::Minute, "a digit above 2 is a whole hour");
    });
}

#[gpui::test]
fn enter_confirms_only_a_time_inside_the_limits(cx: &mut TestAppContext) {
    let hm = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
    let clock = cx.new(|cx| ClockState::new(hm(9, 0), cx));
    let done = std::rc::Rc::new(std::cell::Cell::new(None));
    let seen = done.clone();
    cx.update(|cx| {
        cx.subscribe(&clock, move |_, e: &ui_kit::clock::ClockEvent, _| {
            if let ui_kit::clock::ClockEvent::Done(t) = e {
                seen.set(Some(*t));
            }
        })
        .detach()
    });
    clock.update(cx, |c, cx| {
        c.suggest(hm(0, 30), cx);
        c.set_limits(Some(hm(23, 30)), None);
        c.confirm(cx);
        c.confirm(cx);
        assert_eq!(c.time(), hm(23, 30), "the suggestion moves inside");
    });
    assert_eq!(done.get(), Some(hm(23, 30)));
}

#[gpui::test]
fn enter_picks_and_confirms_in_one_event(cx: &mut TestAppContext) {
    use ui_kit::calendar::CalendarEvent;
    let cal = cx.new(|cx| {
        let mut c = CalendarState::new(cx).with_today(d(2026, 11, 26));
        c.set_date(d(2026, 11, 30));
        c
    });
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let log = seen.clone();
    cx.update(|cx| {
        cx.subscribe(&cal, move |_, e: &CalendarEvent, _| {
            log.borrow_mut().push(match e {
                CalendarEvent::Selected(d) => ("selected", d.start()),
                CalendarEvent::Confirmed(d) => ("confirmed", d.start()),
            })
        })
        .detach()
    });
    cal.update(cx, |c, cx| {
        c.nav(Nav::Right, cx);
        c.nav(Nav::Pick, cx);
    });
    cx.run_until_parked();
    assert_eq!(*seen.borrow(), [("confirmed", Some(d(2026, 12, 1)))]);
}

#[gpui::test]
fn an_hour_open_only_for_the_exception_takes_its_exact_time(cx: &mut TestAppContext) {
    let hm = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
    let clock = cx.new(|cx| ClockState::new(hm(11, 30), cx));
    clock.update(cx, |c, cx| {
        c.set_limits(Some(hm(11, 0)), None);
        c.also_allow(Some(hm(10, 0)));
        c.step(-1, cx);
        assert_eq!(c.time(), hm(10, 0), "not 10:30, clamped back to 11:00");
    });
}
