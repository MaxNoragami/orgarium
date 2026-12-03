//! The calendar element: header with month and year toggles, then days,
//! months or years. It draws the state, the picked days, the band and the
//! disabled days its owner gives it, and sends every press, move, release
//! and key to the owner as one [`CalendarEvent`]. Over a day the owner
//! calls a grip, the pointer is an open hand; while the owner says an end
//! is held, it is a closed hand everywhere.
//!
//! Derived from GPUI Kit's `gpui-base` calendar and the `gpui-component`
//! styled facade (Apache-2.0); see NOTICE.
use super::day::{SQUIRCLE, band_bars, cap, shades};
use super::grid::{DOT, ROW, WIDTH, day_at};
use super::pointer::{Held, Press, follow};
use super::state::{CalendarEvent, CalendarState, CalendarView, Nav};
use crate::{Button, CONTEXT, Icon, Palette, Probed, look};
use chrono::{Datelike, NaiveDate};
use gpui::{
    AccessibleAction, Action, App, Bounds, CursorStyle, Div, ElementId, FocusHandle, FontWeight,
    HitboxBehavior, Hsla, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement, Pixels, RenderOnce, Role, Stateful, StatefulInteractiveElement,
    Styled, Window, canvas, div, prelude::FluentBuilder, px,
};
use std::{cell::Cell, rc::Rc};

/// The days of the months before and after: muted beside this month's ink.
pub fn other_month(p: &Palette) -> Hsla {
    p.muted
}

pub(super) const FULL_MONTHS: [&str; 12] = [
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
/// The days' grid, by name, for the pointer's shape over it.
const NAME: &str = "calendar-days";

const WEEKDAYS: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];

type Handler = Rc<dyn Fn(&CalendarEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Calendar {
    id: ElementId,
    pub(super) state: CalendarState,
    focus: FocusHandle,
    pub(super) palette: Palette,
    marks: Vec<NaiveDate>,
    band: Option<(NaiveDate, NaiveDate)>,
    disabled: Vec<NaiveDate>,
    keys_disabled: Option<Vec<NaiveDate>>,
    grips: Vec<NaiveDate>,
    grabbing: bool,
    held: Option<Held>,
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
            keys_disabled: None,
            grips: Vec::new(),
            grabbing: false,
            held: None,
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

    /// Days drawn as not pickable while the keyboard is in use, where they
    /// differ from the pointer's.
    pub fn keys_disabled(mut self, days: impl IntoIterator<Item = NaiveDate>) -> Self {
        self.keys_disabled = Some(days.into_iter().collect());
        self
    }

    /// Days a press grabs to drag, such as the ends of a range.
    pub fn grips(mut self, days: impl IntoIterator<Item = NaiveDate>) -> Self {
        self.grips = days.into_iter().collect();
        self
    }

    /// Whether a drag holds a grip now.
    pub fn grabbing(mut self, on: bool) -> Self {
        self.grabbing = on;
        self
    }

    /// Can `day` be picked: by the keys while they are in use, else by
    /// the pointer.
    fn allowed(&self, day: NaiveDate, keyboard: bool) -> bool {
        let disabled = match (&self.keys_disabled, keyboard) {
            (Some(keys), true) => keys,
            _ => &self.disabled,
        };
        !disabled.contains(&day)
    }

    /// The pointer's shape over `day`.
    fn pointer(&self, day: NaiveDate, keyboard: bool) -> CursorStyle {
        match () {
            _ if self.grabbing => CursorStyle::ClosedHand,
            _ if self.grips.contains(&day) => CursorStyle::OpenHand,
            _ if self.allowed(day, keyboard) => CursorStyle::PointingHand,
            _ => CursorStyle::Arrow,
        }
    }

    /// What the owner does with each event.
    pub fn on_event(mut self, f: impl Fn(&CalendarEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_event = Rc::new(f);
        self
    }

    pub(super) fn send(&self, e: CalendarEvent) -> impl Fn(&mut Window, &mut App) + 'static {
        let f = self.on_event.clone();
        move |w, cx| f(&e, w, cx)
    }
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
            .child(self.grid(weeks.clone(), keyboard).children(rows))
    }

    /// The weeks as one surface: the pointer is always on a day inside it,
    /// so moving between days never leaves the grid. The band is painted
    /// on it, under the days.
    fn grid(&self, weeks: Vec<[NaiveDate; 7]>, keyboard: bool) -> Stateful<Div> {
        let shapes: Vec<_> = weeks
            .iter()
            .flatten()
            .map(|d| (*d, self.pointer(*d, keyboard)))
            .collect();
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let (band, fill) = (self.band, shades(&self.palette).band);
        let hovered = self.state.hovered();
        let grabbing = self.grabbing;
        let weeks = Rc::new(weeks);
        let painted = weeks.clone();
        let at = {
            let (bounds, weeks) = (bounds.clone(), weeks.clone());
            move |p| day_at(bounds.get(), &weeks, p)
        };
        let (press, move_, follow_) = (
            self.on_event.clone(),
            self.on_event.clone(),
            self.on_event.clone(),
        );
        let held = self.held.clone();
        let (h1, h2, h3) = (held.clone(), held.clone(), held);
        let (a1, a2) = (at.clone(), at);
        let shown = weeks.clone();
        div()
            .id("calendar-days")
            .relative()
            .flex()
            .flex_col()
            .child(
                canvas(
                    move |b, window, _| {
                        bounds.set(b);
                        window.insert_hitbox(b, HitboxBehavior::Normal)
                    },
                    move |b, hitbox, window, cx| {
                        let under = day_at(b, &painted, window.mouse_position());
                        let shape = shapes.iter().find(|(d, _)| Some(*d) == under);
                        match (grabbing, shape) {
                            (true, _) => {
                                look::set_pointer(window, cx, NAME, CursorStyle::ClosedHand, None)
                            }
                            (false, Some((_, s))) => {
                                look::set_pointer(window, cx, NAME, *s, Some(&hitbox))
                            }
                            _ => {}
                        }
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
                        if let Some(h) = h3 {
                            follow(h, b, shown, follow_, window);
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, w, cx| {
                if let Some(d) = a1(e.position) {
                    if let Some(h) = &h1 {
                        h.update(cx, |h, _| *h = Some(Press::new(e.position)));
                    }
                    press(&CalendarEvent::Press(d), w, cx);
                }
            })
            .on_mouse_move(move |e: &MouseMoveEvent, w, cx| {
                let pressed = h2.as_ref().is_some_and(|h| h.read(cx).is_some());
                if pressed || e.pressed_button.is_some() {
                    return;
                }
                if let Some(d) = a2(e.position).filter(|d| Some(*d) != hovered) {
                    move_(&CalendarEvent::Hover(Some(d)), w, cx);
                }
            })
            .on_hover({
                let (f, h) = (self.on_event.clone(), self.held.clone());
                move |on, w, cx| {
                    let pressed = h.as_ref().is_some_and(|h| h.read(cx).is_some());
                    if !*on && !pressed {
                        f(&CalendarEvent::Hover(None), w, cx)
                    }
                }
            })
    }

    /// One day: its number, with at most one mark over the band.
    fn day(&self, day: NaiveDate, keyboard: bool) -> Stateful<Div> {
        let s = &self.state;
        let p = self.palette;
        let shade = shades(&p);
        let picked = self.marks.contains(&day);
        let allowed = self.allowed(day, keyboard);
        let banded = self
            .band
            .is_some_and(|(a, b)| a < b && a <= day && day <= b);
        let ground = if banded { shade.band } else { p.paper };
        let hovered = allowed && s.hovered() == Some(day);
        let state = look::State {
            chosen: picked,
            cursor: keyboard && day == s.cursor(),
            hovered: hovered && !keyboard,
            disabled: !allowed,
        };
        let name = move || format!("day-{day}").into();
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
            .map(|d| look::item(d, name, state, fills, ground, false, &p))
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
            .probe(name)
            .relative()
            .flex_1()
            .h(px(ROW))
            .flex()
            .items_center()
            .justify_center()
            .child(face)
    }
}

impl RenderOnce for Calendar {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.held = Some(window.use_keyed_state("calendar-press", cx, |_, _| None));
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
