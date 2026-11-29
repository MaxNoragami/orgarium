//! The picker's card: the type, Date / Time / Repeat tabs, the calendar,
//! the clock or the repeat and reminder choices, and Remove / Done. Every
//! control is a kit component; what each does is in its tooltip.
use crate::picker::{PickerHost, Step, today};
use crate::picker_ends::PickerEnds;
use crate::stamp::*;
use crate::{Cancel, style};
use chrono::Datelike;
use gpui::{
    AnyElement, ClickEvent, Context, Div, InteractiveElement, IntoElement, ParentElement,
    SharedString, Styled, Window, anchored, deferred, div, prelude::FluentBuilder, px,
};
use org_model::{RepeatKind, Repeater, Timestamp, Unit, Warning};
use ui_kit::{Button, Segmented, calendar::Calendar, clock::Clock};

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
        Some(r) => format!("↻ {}", short_repeat(&r)),
        None if stamp.warning.is_some() => "Remind".into(),
        None => "Repeat".into(),
    };
    [date.into(), time.into(), repeat.into()]
}

pub(crate) trait PickerOverlay: PickerHost {
    /// Change the stamp with `f` from a control in the card.
    fn tweak(
        &self,
        f: impl Fn(&mut Timestamp) + 'static,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static {
        cx.listener(move |v, _: &ClickEvent, _, cx| {
            let Some(p) = v.picker().as_ref() else { return };
            let mut stamp = p.stamp.clone();
            f(&mut stamp);
            v.set_stamp(stamp, cx);
        })
    }

    fn tabs(&self, cx: &mut Context<Self>) -> Option<Segmented> {
        let p = self.picker().as_ref()?;
        let pal = style::palette();
        let tabs = [
            ("picker-date", Step::Date, "Pick the day  Tab"),
            ("picker-time", Step::Time, "Pick the time  Tab"),
            ("picker-repeat", Step::Repeat, "Repeat and remind  Tab"),
        ];
        let mut row = Segmented::new("picker-tabs", "View", pal).tabs();
        for ((id, step, about), label) in tabs.into_iter().zip(tab_labels(&p.stamp)) {
            row = row.item(
                Button::new(id, label, pal)
                    .on(p.step == step)
                    .about(about)
                    .on_click(cx.listener(move |v, _, window, cx| v.show_step(step, window, cx))),
            );
        }
        Some(row)
    }

    fn repeat_row(&self, r: Option<Repeater>, cx: &mut Context<Self>) -> Segmented {
        let pal = style::palette();
        let mut row = Segmented::new("repeat", "Repeat", pal);
        for (label, every) in REPEATS {
            let f = self.tweak(
                move |t| {
                    t.repeater = every.map(|(value, unit)| Repeater {
                        kind: t.repeater.map_or(RepeatKind::Cumulate, |r| r.kind),
                        value,
                        unit,
                        deadline: None,
                    })
                },
                cx,
            );
            let on = r.map(|r| (r.value, r.unit)) == every;
            let about = match every {
                Some((_, unit)) => format!("Every {}", crate::dates::unit(unit, 1)),
                None => "Does not repeat".into(),
            };
            row = row.item(
                Button::new(format!("repeat-{label}"), label, pal)
                    .on(on)
                    .about(about)
                    .on_click(f),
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

    fn then_row(&self, r: Repeater, cx: &mut Context<Self>) -> Segmented {
        let pal = style::palette();
        let mut row = Segmented::new("repeat-kind", "Then", pal);
        for (label, kind, about) in KINDS {
            let f = self.tweak(
                move |t| {
                    if let Some(r) = &mut t.repeater {
                        r.kind = kind;
                    }
                },
                cx,
            );
            row = row.item(
                Button::new(format!("kind-{label}"), label, pal)
                    .on(r.kind == kind)
                    .about(about)
                    .on_click(f),
            );
        }
        row
    }

    fn remind_row(&self, w: Option<Warning>, cx: &mut Context<Self>) -> Segmented {
        let pal = style::palette();
        let mut row = Segmented::new("remind", "Remind", pal);
        for (label, before) in WARNINGS {
            let f = self.tweak(
                move |t| {
                    t.warning = before.map(|(value, unit)| Warning {
                        first_only: false,
                        value,
                        unit,
                    })
                },
                cx,
            );
            let about = match before {
                Some(_) => format!("Remind {label} before"),
                None => "No reminder".into(),
            };
            let on = w.map(|w| (w.value, w.unit)) == before;
            row = row.item(
                Button::new(format!("warn-{label}"), label, pal)
                    .on(on)
                    .about(about)
                    .on_click(f),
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

    fn options(&self, cx: &mut Context<Self>) -> Div {
        let Some(p) = self.picker().as_ref() else {
            return div();
        };
        let (rep, warn) = (p.stamp.repeater, p.stamp.warning);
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

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let pal = style::palette();
        let step = self.picker().as_ref().map(|p| p.step);
        let done = cx.listener(|v, _, window, cx| {
            let stamp = v.picker().as_ref().map(|p| p.stamp.clone());
            v.apply_date(stamp, window, cx);
        });
        let all_day = cx.listener(|v, _, window, cx| {
            let stamp = v.picker().as_ref().map(|p| with_time(&p.stamp, None));
            v.apply_date(stamp, window, cx);
        });
        div()
            .flex()
            .justify_between()
            .child(
                Button::new("date-remove", "Remove", pal)
                    .about("Take the date out")
                    .on_click(cx.listener(|v, _, window, cx| v.apply_date(None, window, cx))),
            )
            .child(
                div()
                    .flex()
                    .gap_1()
                    .when(step == Some(Step::Time), |d| {
                        d.child(
                            Button::new("no-time", "All day", pal)
                                .about("No time of day")
                                .on_click(all_day),
                        )
                    })
                    .child(
                        Button::new("date-done", "Done", pal)
                            .primary()
                            .about("Write the date  Enter")
                            .on_click(done),
                    ),
            )
    }

    fn picker_body(&self, cx: &mut Context<Self>) -> Option<Div> {
        let p = self.picker().as_ref()?;
        let body = match p.step {
            Step::Date => {
                Calendar::new("picker-calendar", &p.calendar, style::palette()).into_any_element()
            }
            Step::Time => Clock::new("picker-clock", &p.clock, style::palette()).into_any_element(),
            Step::Repeat => self.options(cx).into_any_element(),
        };
        // One height for every tab, so the card holds still; the start and
        // end go under the calendar and over the clock.
        Some(
            div()
                .h(px(376.))
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .when(p.step != Step::Date, |d| d.children(self.ends_row(cx)))
                .child(body)
                .when(p.step == Step::Date, |d| d.children(self.ends_row(cx))),
        )
    }

    fn picker_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.picker().as_ref()?;
        let at = self.picker_anchor()?;
        let label: SharedString = crate::dates::label(&p.stamp, today()).into();
        let card = ui_kit::dialog("picker", label)
            .key_context("DatePicker")
            .on_action(cx.listener(|v, _: &Cancel, window, cx| v.dismiss_picker(window, cx)))
            .track_focus(&p.focus)
            .on_action(cx.listener(|v, _: &crate::Enter, window, cx| {
                let stamp = v.picker().as_ref().map(|p| p.stamp.clone());
                v.apply_date(stamp, window, cx);
            }))
            .on_action(|_: &crate::Up, window, cx| window.focus_prev(cx))
            .on_action(|_: &crate::Down, window, cx| window.focus_next(cx))
            .on_action(
                cx.listener(|v, _: &crate::Indent, window, cx| v.cycle_step(true, window, cx)),
            )
            .on_action(
                cx.listener(|v, _: &crate::Outdent, window, cx| v.cycle_step(false, window, cx)),
            )
            .w(px(312.))
            .p_3()
            .flex()
            .flex_col()
            .gap_2()
            .bg(style::paper())
            .border_1()
            .border_color(style::edge())
            .rounded(px(10.))
            .shadow_lg()
            .font_family(style::SANS)
            .text_size(px(13.))
            .text_color(style::ink())
            .children(self.kind_row(cx))
            .children(self.tabs(cx).map(|t| div().flex().child(t)))
            .children(self.picker_body(cx))
            .children(p.warning_line())
            .child(self.footer(cx));
        Some(
            deferred(
                anchored()
                    .position(at)
                    .snap_to_window_with_margin(px(8.))
                    .child(card.occlude()),
            )
            .into_any_element(),
        )
    }
}

impl<V: PickerHost> PickerOverlay for V {}
