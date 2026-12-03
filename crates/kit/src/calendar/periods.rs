//! The month and year views: a grid of months, or a page of twenty years,
//! with the shown one chosen.
use super::day::shades;
use super::state::CalendarEvent;
use super::view::{Calendar, FULL_MONTHS};
use crate::{Palette, Probed, look};
use chrono::Datelike;
use gpui::{
    Div, ElementId, FontWeight, Hsla, InteractiveElement, ParentElement, Role, SharedString,
    Stateful, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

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
    name: impl crate::probe::Name,
    (chosen, keyboard): (bool, bool),
    text: Hsla,
    p: &Palette,
) -> Stateful<Div> {
    let state = look::State {
        chosen,
        cursor: chosen && keyboard,
        ..Default::default()
    };
    let fills = look::Fills {
        text,
        chosen: (p.on_accent, shades(p).picked),
        cursor: shades(p).cursor,
    };
    look::item(d, name, state, fills, p.paper, true, p)
        .when(chosen, |d| d.font_weight(FontWeight::SEMIBOLD))
}

impl Calendar {
    pub(super) fn months(&self, keyboard: bool) -> Div {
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
                .probe(move || format!("month-{m}").into())
                .child(MONTHS[m as usize - 1])
                .on_click(move |_, w, cx| send(w, cx));
                mark(
                    d,
                    move || format!("month-{m}").into(),
                    (m == current, keyboard),
                    p.ink,
                    &p,
                )
            }))
    }

    pub(super) fn years(&self, keyboard: bool) -> Div {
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
                    .probe(move || format!("year-{y}").into())
                    .child(y.to_string())
                    .on_click(move |_, w, cx| send(w, cx));
                let text = if y == s.today().year() {
                    p.accent
                } else {
                    p.ink
                };
                mark(
                    d,
                    move || format!("year-{y}").into(),
                    (y == current, keyboard),
                    text,
                    &p,
                )
            }))
    }
}
