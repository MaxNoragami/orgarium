//! The calendar element: header with month and year toggles, then days,
//! months or years. It draws the state, the picked days, the band and the
//! disabled days its owner gives it, and sends every press, move, release
//! and key to the owner as one [`CalendarEvent`].
//!
//! Derived from GPUI Kit's `gpui-base` calendar and the `gpui-component`
//! styled facade (Apache-2.0); see NOTICE.
use super::day::{SQUIRCLE, band_bars, cap, shades};
use super::grid::{DOT, ROW, WIDTH, day_at};
use super::state::{CalendarEvent, CalendarState, CalendarView, Nav};
use crate::{Button, CONTEXT, Icon, Palette, look};
use chrono::{Datelike, NaiveDate};
use gpui::{
    AccessibleAction, Action, App, Bounds, Div, ElementId, FocusHandle, FontWeight, Hsla,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, RenderOnce, Role, SharedString, Stateful, StatefulInteractiveElement,
    Styled, Window, canvas, div, prelude::FluentBuilder, px,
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
fn item(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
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
}

/// Fill the chosen month or year, named `name`, as a picked day; with the keyboard in use, the cursor is on it.
fn mark(
    d: Stateful<Div>,
    name: String,
    (chosen, keyboard): (bool, bool),
    text: Hsla,
    p: &Palette,
) -> Stateful<Div> {
    let state = look::State {
        chosen,
        cursor: chosen && keyboard,
        hovered: false,
    };
    let fills = look::Fills {
        text,
        chosen: (p.on_accent, shades(p).picked),
        cursor: shades(p).cursor,
    };
    look::item(d, name, state, fills, p.paper, true, p)
        .when(chosen, |d| d.font_weight(FontWeight::SEMIBOLD))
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

    fn days(&self, keyboard: bool) -> Div {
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
            div()
                .flex()
                .children(week.iter().map(|day| self.day(*day, keyboard)))
        });
        div()
            .flex()
            .flex_col()
            .child(names)
            .child(self.grid(weeks.clone()).children(rows))
    }

    /// The weeks as one surface: the pointer is always on a day inside it,
    /// so moving between days never leaves the grid. The band is painted
    /// on it, under the days.
    fn grid(&self, weeks: Vec<[NaiveDate; 7]>) -> Stateful<Div> {
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let (band, fill) = (self.band, shades(&self.palette).band);
        let hovered = self.state.hovered();
        let weeks = Rc::new(weeks);
        let painted = weeks.clone();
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
                canvas(
                    move |b, _, _| bounds.set(b),
                    move |b, _, window, cx| {
                        for bar in band_bars(b, &painted, band) {
                            let r = |round| if round { px(DOT / 2.) } else { px(0.) };
                            let (left, right) = (r(bar.round_left), r(bar.round_right));
                            let corners = gpui::Corners {
                                top_left: left,
                                bottom_left: left,
                                top_right: right,
                                bottom_right: right,
                            };
                            let quad = gpui::fill(bar.bounds, fill).corner_radii(corners);
                            look::paint_bar(quad, window, cx);
                        }
                    },
                )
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

    /// One day: its number, with at most one mark over the band.
    fn day(&self, day: NaiveDate, keyboard: bool) -> Stateful<Div> {
        let s = &self.state;
        let p = self.palette;
        let shade = shades(&p);
        let picked = self.marks.contains(&day);
        let allowed = !self.disabled.contains(&day);
        let banded = self
            .band
            .is_some_and(|(a, b)| a < b && a <= day && day <= b);
        let ground = if banded { shade.band } else { p.paper };
        let hovered = allowed && s.hovered() == Some(day);
        let state = look::State {
            chosen: picked,
            cursor: keyboard && day == s.cursor(),
            hovered: hovered && !keyboard,
        };
        let name = format!("day-{day}");
        // Days inside a band keep the ink, as on the paper. A disabled day
        // fades its number; the fade is in the color the look paints and records.
        let text = match () {
            _ if day == s.today() => p.accent,
            _ if day.month() != s.month() && !banded => other_month(&p),
            _ => p.ink,
        };
        let text = if allowed || picked {
            text
        } else {
            text.opacity(0.35)
        };
        let fills = look::Fills {
            text,
            chosen: (p.on_accent, shade.picked),
            cursor: shade.cursor,
        };
        let face = div()
            .size(px(DOT))
            .flex()
            .items_center()
            .justify_center()
            .map(|d| match (picked, cap(day, self.band)) {
                (false, _) => d.rounded(px(SQUIRCLE)),
                (true, (true, true)) => d.rounded_full(),
                (true, (true, false)) => d.rounded_l(px(DOT / 2.)),
                (true, _) => d.rounded_r(px(DOT / 2.)),
            })
            .map(|d| look::item(d, name.clone(), state, fills, ground, false, &p))
            .when(picked, |d| d.font_weight(FontWeight::SEMIBOLD))
            .when(day == s.today(), |d| d.font_weight(FontWeight::BOLD))
            .child(day.day().to_string());
        let activate = self.send(CalendarEvent::Activate(day));
        div()
            .id(("calendar-day", day.num_days_from_ce() as usize))
            .role(Role::Button)
            .aria_label(day.format("%A %-d %B %Y").to_string())
            .aria_selected(picked)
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
            .child(face)
    }

    fn months(&self, keyboard: bool) -> Div {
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
                )
                .h(px(40.))
                .child(crate::probe(format!("month-{m}")))
                .child(MONTHS[m as usize - 1])
                .on_click(move |_, w, cx| send(w, cx));
                mark(d, format!("month-{m}"), (m == current, keyboard), p.ink, &p)
            }))
    }

    fn years(&self, keyboard: bool) -> Div {
        let s = &self.state;
        let p = self.palette;
        let current = s.year();
        div()
            .grid()
            .grid_cols(5)
            .gap(px(4.))
            .children(s.years_on_page().map(|y| {
                let send = self.send(CalendarEvent::Year(y));
                let d = item(("calendar-pick-year", y as usize), y.to_string())
                    .h(px(36.))
                    .child(crate::probe(format!("year-{y}")))
                    .child(y.to_string())
                    .on_click(move |_, w, cx| send(w, cx));
                let text = if y == s.today().year() {
                    p.accent
                } else {
                    p.ink
                };
                mark(d, format!("year-{y}"), (y == current, keyboard), text, &p)
            }))
    }
}

impl RenderOnce for Calendar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let keyboard = self.focus.is_focused(window) && look::keyboard(window, cx);
        let body = match self.state.view() {
            CalendarView::Day => self.days(keyboard),
            CalendarView::Month => self.months(keyboard),
            CalendarView::Year => self.years(keyboard),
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
