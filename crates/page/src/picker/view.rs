//! The picker's card: the type, Date / Time / Repeat tabs, the calendar,
//! the clock or the repeat and reminder choices, and Remove / Done. Every
//! control is a kit component; what each does is in its tooltip.
use super::stamp::*;
use super::{Action, PickState, Tab, today};
use crate::view::TextPage;
use crate::{Cancel, style};
use chrono::{Datelike, NaiveTime};
use gpui::{
    AnyElement, ClickEvent, Context, Div, InteractiveElement, IntoElement, ParentElement,
    SharedString, Styled, Window, anchored, deferred, div, prelude::FluentBuilder, px,
};
use org_model::{RepeatKind, Repeater, Timestamp, Unit, Warning};
use ui_kit::{Button, Probed, Segmented, calendar::Calendar, clock::Clock};

/// A labelled row holding a segmented control.
fn row(name: &'static str, choices: Segmented) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(
            div()
                .w(px(48.))
                .text_size(px(12.))
                .text_color(style::ink())
                .child(name),
        )
        .child(choices)
}

const REPEATS: [(&str, Option<(u32, Unit)>); 5] = [
    ("Off", None),
    ("Day", Some((1, Unit::Day))),
    ("Week", Some((1, Unit::Week))),
    ("Month", Some((1, Unit::Month))),
    ("Year", Some((1, Unit::Year))),
];

const KINDS: [(&str, RepeatKind, &str); 3] = [
    (
        "Next",
        RepeatKind::Cumulate,
        "Shift by one interval when done (+)",
    ),
    (
        "Future",
        RepeatKind::CatchUp,
        "Shift until in the future (++)",
    ),
    (
        "From done",
        RepeatKind::Restart,
        "Count from the day it is done (.+)",
    ),
];

const WARNINGS: [(&str, Option<(u32, Unit)>); 4] = [
    ("Off", None),
    ("1 day", Some((1, Unit::Day))),
    ("3 days", Some((3, Unit::Day))),
    ("1 week", Some((1, Unit::Week))),
];

/// A repeat in a word or two, for the tab.
fn short_repeat(r: &Repeater) -> String {
    match (r.value, r.unit) {
        (1, Unit::Hour) => "Hourly".into(),
        (1, Unit::Day) => "Daily".into(),
        (1, Unit::Week) => "Weekly".into(),
        (1, Unit::Month) => "Monthly".into(),
        (1, Unit::Year) => "Yearly".into(),
        (n, u) => format!("Every {n}{}", u.as_char()),
    }
}

fn tab_labels(stamp: &Timestamp) -> [SharedString; 3] {
    let this_year = today().year();
    let date = date_of(stamp).map_or("Date".into(), |d| {
        let f = if d.year() == this_year {
            "%a %-d %b"
        } else {
            "%-d %b %Y"
        };
        d.format(f).to_string()
    });
    let time = time_of(stamp).map_or("Add time".into(), |t| t.format("%H:%M").to_string());
    let repeat = match stamp.repeater {
        Some(r) => short_repeat(&r),
        None if stamp.warning.is_some() => "Remind".into(),
        None => "Repeat".into(),
    };
    [date.into(), time.into(), repeat.into()]
}

impl TextPage {
    /// A click that sends `a` to the picker.
    pub(crate) fn act(
        &self,
        a: Action,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static {
        cx.listener(move |v, _: &ClickEvent, window, cx| v.pick(a, window, cx))
    }

    pub(crate) fn tabs(&self, s: &PickState, cx: &mut Context<Self>) -> Segmented {
        let pal = style::palette();
        let tabs = [
            ("picker-date", Tab::Date, "Pick the day  Tab"),
            ("picker-time", Tab::Time, "Pick the time  Tab"),
            ("picker-repeat", Tab::Repeat, "Repeat and remind  Tab"),
        ];
        let mut row = Segmented::new("picker-tabs", "View", pal).tabs();
        let repeats = s.stamp.repeater.is_some();
        for ((id, tab, about), label) in tabs.into_iter().zip(tab_labels(&s.stamp)) {
            let icon = (tab == Tab::Repeat && repeats).then_some(ui_kit::Icon::Repeat);
            row = row.item(
                Button::new(id, label.clone(), pal)
                    .when_some(icon, |b, i| b.icon(i).label(format!("Repeats {label}")))
                    .on(s.tab == tab)
                    .about(about)
                    .on_click(self.act(Action::Tab(tab), cx)),
            );
        }
        row
    }

    pub(crate) fn repeat_row(&self, r: Option<Repeater>, cx: &mut Context<Self>) -> Segmented {
        let pal = style::palette();
        let mut row = Segmented::new("repeat", "Repeat", pal);
        for (label, every) in REPEATS {
            let on = r.map(|r| (r.value, r.unit)) == every;
            let about = match every {
                Some((_, unit)) => format!("Every {}", crate::dates::unit(unit, 1)),
                None => "Does not repeat".into(),
            };
            row = row.item(
                Button::new(format!("repeat-{label}"), label, pal)
                    .on(on)
                    .about(about)
                    .on_click(self.act(Action::Repeat(every), cx)),
            );
        }
        match r.filter(|r| !REPEATS.iter().any(|(_, e)| *e == Some((r.value, r.unit)))) {
            Some(r) => row.item(
                Button::new(
                    "repeat-custom",
                    format!("{}{}", r.value, r.unit.as_char()),
                    pal,
                )
                .on(true)
                .about(format!("Every {}", crate::dates::unit(r.unit, r.value))),
            ),
            None => row,
        }
    }

    pub(crate) fn then_row(&self, r: Repeater, cx: &mut Context<Self>) -> Segmented {
        let pal = style::palette();
        let mut row = Segmented::new("repeat-kind", "Then", pal);
        for (label, kind, about) in KINDS {
            row = row.item(
                Button::new(format!("kind-{label}"), label, pal)
                    .on(r.kind == kind)
                    .about(about)
                    .on_click(self.act(Action::RepeatKind(kind), cx)),
            );
        }
        row
    }

    pub(crate) fn remind_row(&self, w: Option<Warning>, cx: &mut Context<Self>) -> Segmented {
        let pal = style::palette();
        let mut row = Segmented::new("remind", "Remind", pal);
        for (label, before) in WARNINGS {
            let about = match before {
                Some(_) => format!("Remind {label} before"),
                None => "No reminder".into(),
            };
            let on = w.map(|w| (w.value, w.unit)) == before;
            row = row.item(
                Button::new(format!("warn-{label}"), label, pal)
                    .on(on)
                    .about(about)
                    .on_click(self.act(Action::Remind(before), cx)),
            );
        }
        match w.filter(|w| !WARNINGS.iter().any(|(_, b)| *b == Some((w.value, w.unit)))) {
            Some(w) => row.item(
                Button::new(
                    "warn-custom",
                    format!("{}{}", w.value, w.unit.as_char()),
                    pal,
                )
                .on(true)
                .about(format!(
                    "Remind {} before",
                    crate::dates::unit(w.unit, w.value)
                )),
            ),
            None => row,
        }
    }

    pub(crate) fn options(&self, s: &PickState, cx: &mut Context<Self>) -> Div {
        let (rep, warn) = (s.stamp.repeater, s.stamp.warning);
        div()
            .w_full()
            .pt_2()
            .flex()
            .flex_col()
            .gap_3()
            .child(row("Repeat", self.repeat_row(rep, cx)))
            .children(rep.map(|r| row("Then", self.then_row(r, cx))))
            .child(row("Remind", self.remind_row(warn, cx)))
    }

    pub(crate) fn footer(&self, s: &PickState, cx: &mut Context<Self>) -> Div {
        let pal = style::palette();
        div()
            .flex()
            .justify_between()
            .child(
                Button::new("date-remove", "Remove", pal)
                    .about("Take the date out")
                    .on_click(self.act(Action::Remove, cx)),
            )
            .child(
                div()
                    .flex()
                    .gap_1()
                    .when(s.tab == Tab::Time, |d| {
                        d.child(
                            Button::new("no-time", "All day", pal)
                                .about("No time of day")
                                .disabled(s.without_times().is_none())
                                .on_click(self.act(Action::AllDay, cx)),
                        )
                    })
                    .child(
                        Button::new("date-done", "Done", pal)
                            .primary()
                            .when_some(self.picker.as_ref(), |b, p| b.track_focus(&p.done))
                            .about("Write the date  Enter")
                            .on_click(self.act(Action::Done, cx)),
                    ),
            )
    }

    /// The calendar or the clock, drawn from the state, sending its events.
    fn control(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.picker.as_ref()?;
        let s = &p.state;
        let pal = style::palette();
        Some(match s.tab {
            Tab::Date => {
                let days: Vec<_> = s.calendar.weeks().into_iter().flatten().collect();
                let not = |keys| days.iter().filter(move |d| !s.takes(**d, keys)).copied();
                Calendar::new("picker-calendar", &s.calendar, &p.calendar, pal)
                    .marks(s.marks())
                    .band(s.band())
                    .disabled(not(false).collect::<Vec<_>>())
                    .keys_disabled(not(true).collect::<Vec<_>>())
                    .grips(s.grips())
                    .grabbing(s.grabbed().is_some())
                    .on_event(
                        cx.listener(|v, e, window, cx| v.pick(Action::Calendar(*e), window, cx)),
                    )
                    .into_any_element()
            }
            Tab::Time => {
                let at = |h: u32, m: u32| NaiveTime::from_hms_opt(h, m, 0).unwrap_or_default();
                let hours = (0..24).filter(|h| !(0..60).any(|m| s.allows_time(at(*h, m))));
                let hour = s.clock.hour();
                let minutes = (0..60).filter(|m| !s.allows_time(at(hour, *m)));
                Clock::new("picker-clock", &s.clock, &p.clock, pal)
                    .disabled(hours.collect(), minutes.collect())
                    .on_event(cx.listener(|v, e, window, cx| v.pick(Action::Clock(*e), window, cx)))
                    .into_any_element()
            }
            Tab::Repeat => self.options(s, cx).into_any_element(),
        })
    }

    pub(crate) fn picker_body(&self, cx: &mut Context<Self>) -> Option<Div> {
        let tab = self.picker.as_ref()?.state.tab;
        let body = self.control(cx)?;
        // One height for every tab, so the card holds still; the start and
        // end go under the calendar and over the clock.
        Some(
            div()
                .h(px(376.))
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .when(tab != Tab::Date, |d| d.children(self.ends_row(cx)))
                .child(body)
                .when(tab == Tab::Date, |d| d.children(self.ends_row(cx))),
        )
    }

    pub(crate) fn picker_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.picker.as_ref()?;
        let s = &p.state;
        let at = self.picker_at()?;
        let label: SharedString = crate::dates::label(&s.stamp, today()).into();
        let warning = s.warning().map(|text| {
            div()
                .text_size(px(12.))
                .text_color(style::warn())
                .child(text)
        });
        let card = ui_kit::card(ui_kit::dialog("picker", label), &style::palette())
            .key_context("DatePicker")
            .on_action(cx.listener(|v, _: &Cancel, window, cx| v.pick(Action::Escape, window, cx)))
            .track_focus(&p.focus)
            .on_action(
                cx.listener(|v, _: &crate::Enter, window, cx| v.pick(Action::Done, window, cx)),
            )
            .on_action(|_: &crate::Up, window, cx| window.focus_prev(cx))
            .on_action(|_: &crate::Down, window, cx| window.focus_next(cx))
            .on_action(cx.listener(|v, _: &crate::Indent, window, cx| {
                v.pick(Action::NextTab(true), window, cx)
            }))
            .on_action(cx.listener(|v, _: &crate::Outdent, window, cx| {
                v.pick(Action::NextTab(false), window, cx)
            }))
            .w(px(312.))
            .p_3()
            .flex()
            .flex_col()
            .gap_2()
            .font_family(style::SANS)
            .text_size(px(13.))
            .text_color(style::ink())
            .children(self.kind_row(cx))
            .child(div().flex().child(self.tabs(s, cx)))
            .children(self.picker_body(cx))
            .children(warning)
            .child(self.footer(s, cx));
        Some(
            deferred(
                anchored()
                    .position(at)
                    .snap_to_window_with_margin(px(8.))
                    .child(card.surfaced().block_mouse_except_scroll()),
            )
            .into_any_element(),
        )
    }
}
