//! A month grid: weeks from Monday, today outlined, the picked day filled.
use crate::style;
use chrono::{Datelike, Days, Months, NaiveDate};
use gpui::{
    App, ClickEvent, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use std::rc::Rc;

pub type OnDay = Rc<dyn Fn(NaiveDate, &mut Window, &mut App)>;
pub type OnMonth = Rc<dyn Fn(i32, &mut Window, &mut App)>;

/// First day of the month containing `d`.
pub fn first_of(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap_or(d)
}

/// `months` after (or before) the month starting at `first`.
pub fn shift(first: NaiveDate, months: i32) -> NaiveDate {
    let m = Months::new(months.unsigned_abs());
    let d = if months >= 0 {
        first.checked_add_months(m)
    } else {
        first.checked_sub_months(m)
    };
    d.unwrap_or(first)
}

/// The six weeks shown for the month starting at `first`.
pub fn weeks(first: NaiveDate) -> Vec<[NaiveDate; 7]> {
    let back = first.weekday().num_days_from_monday();
    let start = first - Days::new(back.into());
    (0..6)
        .map(|w| std::array::from_fn(|d| start + Days::new((w * 7 + d) as u64)))
        .collect()
}

pub fn grid(
    id: &'static str,
    first: NaiveDate,
    picked: Option<NaiveDate>,
    today: NaiveDate,
    on_day: OnDay,
    on_month: OnMonth,
) -> impl IntoElement {
    let arrow = |key: &'static str, glyph: &'static str, delta: i32| {
        let on_month = on_month.clone();
        div()
            .id(SharedString::from(format!("{id}-{key}")))
            .w(px(28.))
            .h(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(5.))
            .text_color(style::muted())
            .hover(|d| d.bg(style::chip()).text_color(style::ink()))
            .cursor_pointer()
            .child(glyph)
            .on_click(move |_: &ClickEvent, window, cx| on_month(delta, window, cx))
    };
    let title: SharedString = first.format("%B %Y").to_string().into();
    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .child(arrow("prev", "‹", -1))
        .child(div().font_weight(gpui::FontWeight::MEDIUM).child(title))
        .child(arrow("next", "›", 1));
    let names = div()
        .flex()
        .children(["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"].map(|n| {
            div()
                .flex_1()
                .flex()
                .justify_center()
                .text_size(px(11.))
                .text_color(style::muted())
                .child(n)
        }));
    let rows = weeks(first).into_iter().map(|week| {
        div().flex().children(week.map(|day| {
            let on_day = on_day.clone();
            let outside = day.month() != first.month();
            let is_picked = picked == Some(day);
            div()
                .id((id, day.num_days_from_ce() as usize))
                .flex_1()
                .h(px(28.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.))
                .cursor_pointer()
                .text_color(if outside {
                    style::faint()
                } else {
                    style::ink()
                })
                .when(day == today && !is_picked, |d| {
                    d.border_1().border_color(style::accent())
                })
                .when(is_picked, |d| {
                    d.bg(style::accent()).text_color(style::paper())
                })
                .when(!is_picked, |d| d.hover(|d| d.bg(style::chip())))
                .child(day.day().to_string())
                .on_click(move |_: &ClickEvent, window, cx| on_day(day, window, cx))
        }))
    });
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(header)
        .child(names)
        .children(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weeks_start_on_monday() {
        let nov = NaiveDate::from_ymd_opt(2026, 11, 1).unwrap();
        let w = weeks(nov);
        assert_eq!(w[0][0], NaiveDate::from_ymd_opt(2026, 10, 26).unwrap());
        assert_eq!(w[0][6], nov);
        assert_eq!(
            shift(nov, -1),
            NaiveDate::from_ymd_opt(2026, 10, 1).unwrap()
        );
    }
}
