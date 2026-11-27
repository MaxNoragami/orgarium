//! The calendar element: header with month and year toggles, then days,
//! months or years. Styled by a [`Palette`]; every item is a named button.
//!
//! Derived from GPUI Kit's `gpui-base` calendar and the `gpui-component`
//! styled facade (Apache-2.0); see NOTICE.
use super::state::{CalendarState, CalendarView, Nav};
use crate::{CONTEXT, Palette};
use chrono::{Datelike, NaiveDate};
use gpui::{
    Action, App, Div, ElementId, Entity, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const FULL_MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAYS: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];

#[derive(IntoElement)]
pub struct Calendar {
    id: ElementId,
    state: Entity<CalendarState>,
    palette: Palette,
}

impl Calendar {
    pub fn new(id: impl Into<ElementId>, state: &Entity<CalendarState>, palette: Palette) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            palette,
        }
    }
}

/// A pressable item with an accessible name.
fn item(id: impl Into<ElementId>, label: impl Into<SharedString>, p: &Palette) -> Stateful<Div> {
    picked(id, label, false, p)
}

/// An item, filled with the accent when `active`.
fn picked(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    p: &Palette,
) -> Stateful<Div> {
    let (hover, accent, on_accent) = (p.hover, p.accent, p.on_accent);
    div()
        .id(id.into())
        .role(Role::Button)
        .aria_label(label.into())
        .h(px(32.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .border_2()
        .border_color(gpui::transparent_black())
        .cursor_pointer()
        .map(move |d| {
            if active {
                d.bg(accent).text_color(on_accent)
            } else {
                d.hover(move |d| d.bg(hover))
            }
        })
}

/// Ring the keyboard cursor while the calendar has focus.
fn cursor_ring(d: Stateful<Div>, on: bool, p: &Palette) -> Stateful<Div> {
    d.when(on, |d| d.border_color(p.ink.opacity(0.55)))
}

fn on<A: Action>(el: Stateful<Div>, state: &Entity<CalendarState>, nav: Nav) -> Stateful<Div> {
    let state = state.clone();
    el.on_action(move |_: &A, _, cx| {
        state.update(cx, |s, cx| {
            s.nav(nav, cx);
        })
    })
}

impl Calendar {
    fn header(&self, cx: &App) -> Div {
        let s = self.state.read(cx);
        let p = &self.palette;
        let (view, month, year) = (s.view(), s.month(), s.year());
        let arrow = |key: &'static str, glyph: &'static str, forward: bool| {
            let state = self.state.clone();
            let label = if forward { "Next" } else { "Previous" };
            item(key, label, p)
                .child(crate::probe(key))
                .w(px(32.))
                .text_color(p.muted)
                .child(glyph)
                .on_click(move |_, _, cx| {
                    state.update(cx, |s, cx| {
                        s.page(forward);
                        cx.notify();
                    })
                })
        };
        let toggle = |key: &'static str, text: String, to: CalendarView| {
            let state = self.state.clone();
            let open = view == to;
            item(key, text.clone(), p)
                .child(crate::probe(key))
                .px_2()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .when(open, |d| d.bg(p.hover))
                .child(text)
                .on_click(move |_, _, cx| {
                    state.update(cx, |s, cx| {
                        s.set_view(if s.view() == to {
                            CalendarView::Day
                        } else {
                            to
                        });
                        cx.notify();
                    })
                })
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(arrow("calendar-prev", "‹", false))
            .child(
                div()
                    .flex()
                    .child(toggle(
                        "calendar-month",
                        FULL_MONTHS[month as usize - 1].into(),
                        CalendarView::Month,
                    ))
                    .child(toggle(
                        "calendar-year",
                        year.to_string(),
                        CalendarView::Year,
                    )),
            )
            .child(arrow("calendar-next", "›", true))
    }

    fn days(&self, focused: bool, cx: &App) -> Div {
        let s = self.state.read(cx);
        let p = self.palette;
        let names = div().flex().children((0..7).map(|k| {
            let i = (s.first_day().num_days_from_monday() as usize + k) % 7;
            div()
                .flex_1()
                .h(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(11.))
                .text_color(p.muted)
                .child(WEEKDAYS[i])
        }));
        let (date, today, cursor, month) = (s.date(), s.today(), s.cursor(), s.month());
        let rows = s.weeks().into_iter().map(|week| {
            div()
                .flex()
                .gap(px(2.))
                .children(week.map(|day: NaiveDate| {
                    let state = self.state.clone();
                    let span = s.span();
                    let ends = span.is_some_and(|(a, b)| day == a || day == b);
                    let between = span.is_some_and(|(a, b)| a < day && day < b);
                    let active = date.is_active(&day);
                    let label = day.format("%A %-d %B %Y").to_string();
                    let id = ("calendar-day", day.num_days_from_ce() as usize);
                    let allowed = s.allows(day);
                    let d = picked(id, label, active, &p)
                        .child(crate::probe(format!("day-{day}")))
                        .flex_1()
                        .when(day.month() != month && !active, |d| d.text_color(p.faint))
                        .when(date.is_in_range(&day) || between, |d| d.bg(p.range))
                        .when(ends && !active, |d| d.border_color(p.accent))
                        .when(day == today && !active, |d| {
                            d.text_color(p.accent).font_weight(gpui::FontWeight::BOLD)
                        })
                        .when(!allowed, |d| d.opacity(0.35).cursor_default())
                        .child(day.day().to_string())
                        .on_click(move |_, _, cx| {
                            state.update(cx, |s, cx| {
                                if s.allows(day) {
                                    s.activate_date(day, cx);
                                }
                            })
                        });
                    cursor_ring(d, focused && day == cursor, &p)
                }))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(names)
            .children(rows)
    }

    fn months(&self, focused: bool, cx: &App) -> Div {
        let s = self.state.read(cx);
        let p = self.palette;
        let current = s.month();
        div()
            .grid()
            .grid_cols(3)
            .gap(px(4.))
            .children((1..=12u32).map(|m| {
                let state = self.state.clone();
                let d = item(
                    ("calendar-pick-month", m as usize),
                    FULL_MONTHS[m as usize - 1],
                    &p,
                )
                .h(px(40.))
                .child(MONTHS[m as usize - 1])
                .on_click(move |_, _, cx| {
                    state.update(cx, |s, cx| {
                        s.select_month(m);
                        cx.notify();
                    })
                });
                cursor_ring(d, focused && m == current, &p)
            }))
    }

    fn years(&self, focused: bool, cx: &App) -> Div {
        let s = self.state.read(cx);
        let p = self.palette;
        let current = s.year();
        div()
            .grid()
            .grid_cols(5)
            .gap(px(4.))
            .children(s.years_on_page().map(|y| {
                let state = self.state.clone();
                let d = item(("calendar-pick-year", y as usize), y.to_string(), &p)
                    .h(px(36.))
                    .child(crate::probe(format!("year-{y}")))
                    .when(y == s.today().year(), |d| d.text_color(p.accent))
                    .child(y.to_string())
                    .on_click(move |_, _, cx| {
                        state.update(cx, |s, cx| {
                            s.select_year(y);
                            cx.notify();
                        })
                    });
                cursor_ring(d, focused && y == current, &p)
            }))
    }
}

impl RenderOnce for Calendar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let s = self.state.read(cx);
        let focus = s.focus_handle.clone();
        let focused = focus.is_focused(window);
        let body = match s.view() {
            CalendarView::Day => self.days(focused, cx),
            CalendarView::Month => self.months(focused, cx),
            CalendarView::Year => self.years(focused, cx),
        };
        let p = self.palette;
        let el = div()
            .id(self.id.clone())
            .key_context(CONTEXT)
            .track_focus(&focus)
            .role(Role::Grid)
            .aria_label("Calendar")
            .w(px(266.))
            .flex()
            .flex_col()
            .gap_1()
            .font_family(p.font)
            .text_size(px(13.))
            .text_color(p.ink)
            .child(self.header(cx))
            .child(body);
        let st = &self.state;
        let el = on::<crate::Left>(el, st, Nav::Left);
        let el = on::<crate::Right>(el, st, Nav::Right);
        let el = on::<crate::Up>(el, st, Nav::Up);
        let el = on::<crate::Down>(el, st, Nav::Down);
        let el = on::<crate::PageUp>(el, st, Nav::PageUp);
        let el = on::<crate::PageDown>(el, st, Nav::PageDown);
        let el = on::<crate::Home>(el, st, Nav::Home);
        let el = on::<crate::End>(el, st, Nav::End);
        on::<crate::Pick>(el, st, Nav::Pick)
    }
}
