//! The calendar element: header with month and year toggles, then days,
//! months or years. Styled by a [`Palette`]; every item is a named button.
//!
//! Derived from GPUI Kit's `gpui-base` calendar and the `gpui-component`
//! styled facade (Apache-2.0); see NOTICE.
use super::state::{CalendarState, CalendarView, Nav};
use crate::{CONTEXT, Palette};
use chrono::{Datelike, NaiveDate};
use gpui::{
    Action, App, Div, ElementId, Entity, FontWeight, Hsla, InteractiveElement, IntoElement,
    ParentElement, RenderOnce, Role, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Window, div, hsla, prelude::FluentBuilder, px, relative,
};

/// The days of the months before and after: quieter than this month's, still 3:1.
pub fn other_month(p: &Palette) -> Hsla {
    p.muted.opacity(0.8)
}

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
    let hover = p.hover;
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
        .hover(move |d| d.bg(hover))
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
        let rows = s.weeks().into_iter().map(|week| {
            div().flex().children(
                week.into_iter()
                    .enumerate()
                    .map(|(col, day)| self.day(s, day, col, focused)),
            )
        });
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(names)
            .children(rows)
    }

    /// One day: a circle, filled at the ends of the band, over the band.
    fn day(&self, s: &CalendarState, day: NaiveDate, col: usize, focused: bool) -> Stateful<Div> {
        let p = self.palette;
        let band = s.band();
        let end = match band {
            Some((a, b)) => day == a || day == b,
            None => s.date().is_active(&day),
        };
        let (left, right) = halves(band, day, col);
        let allowed = s.allows(day);
        let (tint, deep) = pastel(p.accent);
        let strip = (left || right).then(|| {
            div()
                .absolute()
                .top(px(1.))
                .bottom(px(1.))
                .map(|d| {
                    if left {
                        d.left_0()
                    } else {
                        d.left(relative(0.5))
                    }
                })
                .map(|d| {
                    if right {
                        d.right_0()
                    } else {
                        d.right(relative(0.5))
                    }
                })
                .bg(p.range)
                .when(left && col == 0, |d| d.rounded_l(px(15.)))
                .when(right && col == 6, |d| d.rounded_r(px(15.)))
        });
        let circle = div()
            .size(px(30.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_2()
            .border_color(gpui::transparent_black())
            .map(|d| match (end, allowed && s.hovered() == Some(day)) {
                (true, _) => d
                    .bg(tint)
                    .text_color(deep)
                    .font_weight(FontWeight::SEMIBOLD),
                (false, true) => d.bg(p.hover),
                _ => d,
            })
            .when(day.month() != s.month() && !end, |d| {
                d.text_color(other_month(&p))
            })
            .when(day == s.today() && !end, |d| {
                d.text_color(p.accent).font_weight(FontWeight::BOLD)
            })
            .when(!allowed && !end, |d| d.opacity(0.35))
            .when(focused && day == s.cursor(), |d| {
                d.border_color(p.ink.opacity(0.55))
            })
            .child(day.day().to_string());
        let (hover, click) = (self.state.clone(), self.state.clone());
        div()
            .id(("calendar-day", day.num_days_from_ce() as usize))
            .role(Role::Button)
            .aria_label(day.format("%A %-d %B %Y").to_string())
            .aria_selected(end)
            .child(crate::probe(format!("day-{day}")))
            .relative()
            .flex_1()
            .h(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .when(allowed, |d| d.cursor_pointer())
            .children(strip)
            .child(circle)
            .on_hover(move |on, _, cx| {
                hover.update(cx, |s, cx| {
                    if s.hover(day, *on) {
                        cx.notify();
                    }
                })
            })
            .on_click(move |_, _, cx| {
                click.update(cx, |s, cx| {
                    if s.allows(day) {
                        s.activate_date(day, cx);
                    }
                })
            })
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

/// Which halves of `day`, in column `col`, the band covers: toward an
/// end it stops at the circle, and at a week's edge it ends rounded.
pub fn halves(band: Option<(NaiveDate, NaiveDate)>, day: NaiveDate, col: usize) -> (bool, bool) {
    match band {
        Some((a, b)) if a < b && a <= day && day <= b => (
            day > a && !(day == b && col == 0),
            day < b && !(day == a && col == 6),
        ),
        _ => (false, false),
    }
}

/// A soft tint of `c`, and a deep shade of it for text on the tint.
fn pastel(c: Hsla) -> (Hsla, Hsla) {
    (hsla(c.h, 0.6, 0.86, 1.), hsla(c.h, 0.55, 0.28, 1.))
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
