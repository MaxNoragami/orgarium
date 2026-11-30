//! The calendar element: header with month and year toggles, then days,
//! months or years. It draws the state, the picked days, the band and the
//! disabled days its owner gives it, and sends every press, move, release
//! and key to the owner as one [`CalendarEvent`].
//!
//! Derived from GPUI Kit's `gpui-base` calendar and the `gpui-component`
//! styled facade (Apache-2.0); see NOTICE.
use super::grid::{DOT, ROW, WIDTH, day_at, halves};
use super::state::{CalendarEvent, CalendarState, CalendarView, Nav};
use crate::{Button, CONTEXT, Icon, Palette, ring_inside, solid};
use chrono::{Datelike, NaiveDate};
use gpui::{
    AccessibleAction, Action, App, Bounds, Div, ElementId, FocusHandle, FontWeight, Hsla,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, RenderOnce, Role, SharedString, Stateful, StatefulInteractiveElement,
    Styled, Window, canvas, div, prelude::FluentBuilder, px, relative,
};
use std::{cell::Cell, rc::Rc};

/// The days of the months before and after: muted beside this month's ink.
pub fn other_month(p: &Palette) -> Hsla {
    p.muted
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

type Handler = Rc<dyn Fn(&CalendarEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Calendar {
    id: ElementId,
    state: CalendarState,
    focus: FocusHandle,
    palette: Palette,
    marks: Vec<NaiveDate>,
    band: Option<(NaiveDate, NaiveDate)>,
    disabled: Vec<NaiveDate>,
    on_event: Handler,
}

impl Calendar {
    pub fn new(
        id: impl Into<ElementId>,
        state: &CalendarState,
        focus: &FocusHandle,
        palette: Palette,
    ) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            focus: focus.clone(),
            palette,
            marks: Vec::new(),
            band: None,
            disabled: Vec::new(),
            on_event: Rc::new(|_, _, _| {}),
        }
    }

    /// The picked days, drawn filled.
    pub fn marks(mut self, days: impl IntoIterator<Item = NaiveDate>) -> Self {
        self.marks = days.into_iter().collect();
        self
    }

    /// The days drawn as one band, ends included.
    pub fn band(mut self, band: Option<(NaiveDate, NaiveDate)>) -> Self {
        self.band = band;
        self
    }

    /// Days drawn as not pickable.
    pub fn disabled(mut self, days: impl IntoIterator<Item = NaiveDate>) -> Self {
        self.disabled = days.into_iter().collect();
        self
    }

    /// What the owner does with each event.
    pub fn on_event(mut self, f: impl Fn(&CalendarEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_event = Rc::new(f);
        self
    }

    fn send(&self, e: CalendarEvent) -> impl Fn(&mut Window, &mut App) + 'static {
        let f = self.on_event.clone();
        move |w, cx| f(&e, w, cx)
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
        .cursor_pointer()
        .hover(move |d| d.bg(hover))
}

/// Fill the chosen month or year, named `name`, and ring the keyboard cursor while the calendar has focus.
fn mark(d: Stateful<Div>, name: String, chosen: bool, cursor: bool, p: &Palette) -> Stateful<Div> {
    let picked = solid(p.range, p.paper);
    d.when(chosen, |d| {
        d.bg(picked)
            .text_color(p.accent)
            .font_weight(FontWeight::SEMIBOLD)
    })
    .when(cursor, |d| {
        let ground = if chosen { picked } else { p.paper };
        d.shadow(ring_inside(p.ring))
            .child(crate::probe::ring(name, p.ring, ground))
    })
}

/// The keyboard cursor's ring over a day of `ground`, drawn apart from the day so a disabled day's fading leaves it whole.
fn day_ring(name: String, ground: Hsla, p: &Palette) -> Div {
    div()
        .absolute()
        .top(px((ROW - DOT) / 2.))
        .left(relative(0.5))
        .ml(px(-DOT / 2.))
        .size(px(DOT))
        .rounded_full()
        .shadow(ring_inside(p.ring))
        .child(crate::probe::ring(name, p.ring, ground))
}

/// The mark under a picked day's number: an accent dot, so it reads as picked with or without the fill.
fn picked_dot(name: String, p: &Palette) -> Div {
    div()
        .absolute()
        .bottom(px(4.))
        .left(relative(0.5))
        .ml(px(-2.))
        .size(px(4.))
        .rounded_full()
        .bg(p.accent)
        .child(crate::probe::mark(name, p.accent, solid(p.range, p.paper)))
}

fn on<A: Action>(el: Stateful<Div>, f: &Handler, nav: Nav, shift: bool) -> Stateful<Div> {
    let f = f.clone();
    el.on_action(move |_: &A, w, cx| f(&CalendarEvent::Key(nav, shift), w, cx))
}

impl Calendar {
    fn header(&self) -> Div {
        let s = &self.state;
        let p = &self.palette;
        let (view, month, year) = (s.view(), s.month(), s.year());
        let muted = Palette { ink: p.muted, ..*p };
        let arrow = |key: &'static str, icon: Icon, forward: bool| {
            let label = if forward { "Next" } else { "Previous" };
            let send = self.send(CalendarEvent::Page(forward));
            Button::new(key, "", muted)
                .icon(icon)
                .label(label)
                .w(px(32.))
                .h(px(32.))
                .on_click(move |_, w, cx| send(w, cx))
        };
        let toggle = |key: &'static str, text: String, to: CalendarView| {
            let send = self.send(CalendarEvent::View(to));
            Button::new(key, text, *p)
                .on(view == to)
                .h(px(32.))
                .font_weight(FontWeight::SEMIBOLD)
                .on_click(move |_, w, cx| send(w, cx))
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(arrow("calendar-prev", Icon::ChevronLeft, false))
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
            .child(arrow("calendar-next", Icon::ChevronRight, true))
    }

    fn days(&self, focused: bool) -> Div {
        let s = &self.state;
        let p = self.palette;
        let names = div().flex().children((0..7).map(|k| {
            let i = (s.first_day().num_days_from_monday() as usize + k) % 7;
            div()
                .flex_1()
                .h(px(20.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(11.))
                .text_color(p.muted)
                .child(WEEKDAYS[i])
        }));
        let weeks = s.weeks();
        let rows = weeks.iter().map(|week| {
            div().flex().children(
                week.iter()
                    .enumerate()
                    .map(|(col, day)| self.day(*day, col, focused)),
            )
        });
        div()
            .flex()
            .flex_col()
            .child(names)
            .child(self.grid(weeks.clone()).children(rows))
    }

    /// The weeks as one surface: the pointer is always on a day inside it,
    /// so moving between days never leaves the grid.
    fn grid(&self, weeks: Vec<[NaiveDate; 7]>) -> Stateful<Div> {
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let hovered = self.state.hovered();
        let weeks = Rc::new(weeks);
        let at = {
            let (bounds, weeks) = (bounds.clone(), weeks.clone());
            move |p| day_at(bounds.get(), &weeks, p)
        };
        let (f1, f2, f3, f4, f5) = (
            self.on_event.clone(),
            self.on_event.clone(),
            self.on_event.clone(),
            self.on_event.clone(),
            self.on_event.clone(),
        );
        let (a1, a2, a3) = (at.clone(), at.clone(), at);
        div()
            .id("calendar-days")
            .relative()
            .flex()
            .flex_col()
            .child(
                canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {})
                    .absolute()
                    .size_full(),
            )
            .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, w, cx| {
                if let Some(d) = a1(e.position) {
                    f1(&CalendarEvent::Press(d), w, cx);
                }
            })
            .on_mouse_move(move |e: &MouseMoveEvent, w, cx| {
                let Some(d) = a2(e.position).filter(|d| Some(*d) != hovered) else {
                    return;
                };
                match e.pressed_button {
                    Some(MouseButton::Left) => f2(&CalendarEvent::Drag(d), w, cx),
                    _ => f2(&CalendarEvent::Hover(Some(d)), w, cx),
                }
            })
            .on_mouse_up(MouseButton::Left, move |e: &MouseUpEvent, w, cx| {
                f3(&CalendarEvent::Release(a3(e.position)), w, cx)
            })
            .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                f4(&CalendarEvent::Release(None), w, cx)
            })
            .on_hover(move |on, w, cx| {
                if !*on {
                    f5(&CalendarEvent::Hover(None), w, cx)
                }
            })
    }

    /// One day: a circle over the band; a picked one takes the band's tint, made opaque, and the accent.
    fn day(&self, day: NaiveDate, col: usize, focused: bool) -> Stateful<Div> {
        let s = &self.state;
        let p = self.palette;
        let end = self.marks.contains(&day);
        let (left, right) = halves(self.band, day, col);
        // Days inside a band keep the ink, as on the paper.
        let inside = self.band.is_some_and(|(a, b)| a < day && day < b);
        let allowed = !self.disabled.contains(&day);
        let strip = (left || right).then(|| {
            div()
                .absolute()
                .top(px((ROW - DOT) / 2.))
                .bottom(px((ROW - DOT) / 2.))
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
                .when(left && col == 0, |d| d.rounded_l(px(DOT / 2.)))
                .when(right && col == 6, |d| d.rounded_r(px(DOT / 2.)))
        });
        let name = format!("day-{day}");
        let hovered = allowed && s.hovered() == Some(day);
        let ground = match (end, hovered, inside) {
            (true, ..) => solid(p.range, p.paper),
            (false, true, _) => p.hover,
            (false, false, true) => solid(p.range, p.paper),
            _ => p.paper,
        };
        let ring = (focused && day == s.cursor()).then(|| day_ring(name.clone(), ground, &p));
        let circle = div()
            .relative()
            .size(px(DOT))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .map(|d| match (end, hovered) {
                (true, _) => d
                    .bg(solid(p.range, p.paper))
                    .text_color(p.accent)
                    .font_weight(FontWeight::SEMIBOLD),
                (false, true) => d.bg(p.hover),
                _ => d,
            })
            .when(day.month() != s.month() && !end && !inside, |d| {
                d.text_color(other_month(&p))
            })
            .when(day == s.today() && !end, |d| {
                d.text_color(p.accent).font_weight(FontWeight::BOLD)
            })
            .when(!allowed && !end, |d| d.opacity(0.35))
            .child(day.day().to_string())
            .when(end, |d| d.child(picked_dot(name.clone(), &p)));
        let activate = self.send(CalendarEvent::Activate(day));
        div()
            .id(("calendar-day", day.num_days_from_ce() as usize))
            .role(Role::Button)
            .aria_label(day.format("%A %-d %B %Y").to_string())
            .aria_selected(end)
            .on_a11y_action(AccessibleAction::Click, move |_, w, cx| activate(w, cx))
            .when(day == s.cursor(), |d| d.aria_active_descendant())
            .child(crate::probe(name))
            .relative()
            .flex_1()
            .h(px(ROW))
            .flex()
            .items_center()
            .justify_center()
            .when(allowed, |d| d.cursor_pointer())
            .children(strip)
            .child(circle)
            .children(ring)
    }

    fn months(&self, focused: bool) -> Div {
        let p = self.palette;
        let current = self.state.month();
        div()
            .grid()
            .grid_cols(3)
            .gap(px(4.))
            .children((1..=12u32).map(|m| {
                let send = self.send(CalendarEvent::Month(m));
                let d = item(
                    ("calendar-pick-month", m as usize),
                    FULL_MONTHS[m as usize - 1],
                    &p,
                )
                .h(px(40.))
                .child(MONTHS[m as usize - 1])
                .on_click(move |_, w, cx| send(w, cx));
                mark(
                    d,
                    format!("month-{m}"),
                    m == current,
                    focused && m == current,
                    &p,
                )
            }))
    }

    fn years(&self, focused: bool) -> Div {
        let s = &self.state;
        let p = self.palette;
        let current = s.year();
        div()
            .grid()
            .grid_cols(5)
            .gap(px(4.))
            .children(s.years_on_page().map(|y| {
                let send = self.send(CalendarEvent::Year(y));
                let d = item(("calendar-pick-year", y as usize), y.to_string(), &p)
                    .h(px(36.))
                    .child(crate::probe(format!("year-{y}")))
                    .when(y == s.today().year(), |d| d.text_color(p.accent))
                    .child(y.to_string())
                    .on_click(move |_, w, cx| send(w, cx));
                mark(
                    d,
                    format!("year-{y}"),
                    y == current,
                    focused && y == current,
                    &p,
                )
            }))
    }
}

impl RenderOnce for Calendar {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let focused = self.focus.is_focused(window);
        let body = match self.state.view() {
            CalendarView::Day => self.days(focused),
            CalendarView::Month => self.months(focused),
            CalendarView::Year => self.years(focused),
        };
        let p = self.palette;
        let el = div()
            .id(self.id.clone())
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .role(Role::Grid)
            .aria_label("Calendar")
            .w(px(WIDTH))
            .flex()
            .flex_col()
            .gap_1()
            .font_family(p.font)
            .text_size(px(13.))
            .text_color(p.ink)
            .child(self.header())
            .child(body);
        let f = &self.on_event;
        let el = on::<crate::Left>(el, f, Nav::Left, false);
        let el = on::<crate::Right>(el, f, Nav::Right, false);
        let el = on::<crate::Up>(el, f, Nav::Up, false);
        let el = on::<crate::Down>(el, f, Nav::Down, false);
        let el = on::<crate::SelectLeft>(el, f, Nav::Left, true);
        let el = on::<crate::SelectRight>(el, f, Nav::Right, true);
        let el = on::<crate::SelectUp>(el, f, Nav::Up, true);
        let el = on::<crate::SelectDown>(el, f, Nav::Down, true);
        let el = on::<crate::PageUp>(el, f, Nav::PageUp, false);
        let el = on::<crate::PageDown>(el, f, Nav::PageDown, false);
        let el = on::<crate::Home>(el, f, Nav::Home, false);
        let el = on::<crate::End>(el, f, Nav::End, false);
        on::<crate::Pick>(el, f, Nav::Pick, false)
    }
}
