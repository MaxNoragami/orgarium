//! The picker's card: typed field, date and time tabs, the calendar or the
//! clock, repeat and reminder choices, and Remove / Done.
use crate::picker::{Step, today};
use crate::stamp::*;
use crate::view::PageView;
use crate::{Cancel, style};
use chrono::Datelike;
use folio_doc::{RepeatKind, Repeater, Timestamp, Unit, Warning};
use folio_edit::Pos;
use folio_kit::{Palette, calendar::Calendar, clock::Clock};
use gpui::{
    AnyElement, ClickEvent, Context, Div, InteractiveElement, IntoElement, ParentElement, Role,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Window, anchored, deferred, div,
    point, prelude::FluentBuilder, px,
};

pub fn palette() -> Palette {
    Palette {
        ink: style::ink(),
        muted: style::muted(),
        faint: style::faint(),
        accent: style::accent(),
        on_accent: style::paper(),
        hover: style::chip(),
        range: style::accent().opacity(0.12),
        font: style::SANS,
    }
}

/// One segment of a choice row; `on` shows it picked.
fn choice(id: SharedString, label: &str, about: String, on: bool) -> Stateful<Div> {
    div()
        .child(folio_kit::probe(id.clone()))
        .id(id)
        .role(Role::RadioButton)
        .aria_label(SharedString::from(about))
        .flex_1()
        .flex_basis(px(0.))
        .flex()
        .justify_center()
        .py(px(3.))
        .rounded(px(5.))
        .cursor_pointer()
        .text_size(px(12.))
        .map(|d| {
            if on {
                d.bg(style::paper())
                    .text_color(style::accent())
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .shadow_sm()
            } else {
                d.text_color(style::muted())
                    .hover(|d| d.text_color(style::ink()))
            }
        })
        .child(label.to_owned())
}

/// A named row of segments, one of which is picked.
fn row(name: &'static str, items: Vec<Stateful<Div>>) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(
            div()
                .w(px(48.))
                .text_size(px(12.))
                .text_color(style::muted())
                .child(name),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .p(px(2.))
                .rounded(px(7.))
                .bg(style::chip())
                .children(items),
        )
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

impl PageView {
    /// Change the stamp with `f` from a control in the card.
    fn tweak(
        &self,
        f: impl Fn(&mut Timestamp) + 'static,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static {
        cx.listener(move |v, _: &ClickEvent, _, cx| {
            let Some(p) = v.picker.as_ref() else { return };
            let mut stamp = p.stamp.clone();
            f(&mut stamp);
            v.set_stamp(stamp, cx);
        })
    }

    fn tabs(&self, cx: &mut Context<Self>) -> Div {
        let Some(p) = self.picker.as_ref() else {
            return div();
        };
        let this_year = today().year();
        let date: SharedString = date_of(&p.stamp)
            .map_or("Date".into(), |d| {
                let f = if d.year() == this_year {
                    "%a %-d %b"
                } else {
                    "%-d %b %Y"
                };
                d.format(f).to_string()
            })
            .into();
        let time: SharedString = time_of(&p.stamp)
            .map_or("Add time".into(), |t| t.format("%H:%M").to_string())
            .into();
        let tab = |id: &'static str, label: SharedString, step: Step| {
            let on = p.step == step;
            div()
                .id(id)
                .child(folio_kit::probe(id))
                .role(Role::Tab)
                .aria_label(label.clone())
                .flex_1()
                .flex_basis(px(0.))
                .min_w_0()
                .px_2()
                .py(px(5.))
                .flex()
                .justify_center()
                .overflow_hidden()
                .whitespace_nowrap()
                .rounded(px(6.))
                .cursor_pointer()
                .text_size(px(13.))
                .font_weight(gpui::FontWeight::MEDIUM)
                .map(|d| {
                    if on {
                        d.bg(style::paper()).shadow_sm().text_color(style::accent())
                    } else {
                        d.text_color(style::muted())
                            .hover(|d| d.text_color(style::ink()))
                    }
                })
                .child(label)
                .on_click(cx.listener(move |v, _, window, cx| v.show_step(step, window, cx)))
        };
        let repeat: SharedString = match p.stamp.repeater {
            Some(r) => format!("↻ {}", short_repeat(&r)),
            None if p.stamp.warning.is_some() => "Remind".into(),
            None => "Repeat".into(),
        }
        .into();
        div()
            .flex()
            .p(px(2.))
            .rounded(px(8.))
            .bg(style::chip())
            .child(tab("picker-date", date, Step::Date))
            .child(tab("picker-time", time, Step::Time))
            .child(tab("picker-repeat", repeat, Step::Repeat))
    }

    fn options(&self, cx: &mut Context<Self>) -> Div {
        let Some(p) = self.picker.as_ref() else {
            return div();
        };
        let rep = p.stamp.repeater;
        // Values the choices do not offer, kept and named below them.
        let mut custom = Vec::new();
        let mut items = Vec::new();
        for (label, every) in REPEATS {
            let on = rep.map(|r| (r.value, r.unit)) == every;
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
            let about = format!("Repeat: {label}");
            items.push(choice(format!("repeat-{label}").into(), label, about, on).on_click(f));
        }
        if let Some(r) = rep.filter(|r| !REPEATS.iter().any(|(_, e)| *e == Some((r.value, r.unit))))
        {
            custom.push(format!(
                "Repeats every {}",
                crate::dates::unit(r.unit, r.value)
            ));
        }
        let repeat = row("Repeat", items);
        let kinds = rep.map(|r| {
            let items = KINDS
                .iter()
                .map(|&(label, kind, about)| {
                    let f = self.tweak(
                        move |t| {
                            if let Some(r) = &mut t.repeater {
                                r.kind = kind;
                            }
                        },
                        cx,
                    );
                    let id = format!("kind-{label}").into();
                    choice(id, label, about.into(), r.kind == kind).on_click(f)
                })
                .collect();
            row("Then", items)
        });
        let warn = p.stamp.warning;
        let mut items = Vec::new();
        for (label, before) in WARNINGS {
            let on = warn.map(|w| (w.value, w.unit)) == before;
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
            let about = format!("Remind before: {label}");
            items.push(choice(format!("warn-{label}").into(), label, about, on).on_click(f));
        }
        if let Some(w) =
            warn.filter(|w| !WARNINGS.iter().any(|(_, b)| *b == Some((w.value, w.unit))))
        {
            custom.push(format!(
                "Reminds {} before",
                crate::dates::unit(w.unit, w.value)
            ));
        }
        let remind = row("Remind", items);
        div()
            .w_full()
            .pt_2()
            .flex()
            .flex_col()
            .gap_3()
            .child(repeat)
            .children(kinds)
            .child(remind)
            .children(custom.into_iter().map(|c| {
                div()
                    .pl(px(52.))
                    .text_size(px(12.))
                    .text_color(style::accent())
                    .child(c)
            }))
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let button = |id: &'static str, label: &'static str, strong: bool| {
            div()
                .id(id)
                .child(folio_kit::probe(id))
                .role(Role::Button)
                .aria_label(label)
                .px_3()
                .py_1()
                .rounded(px(6.))
                .cursor_pointer()
                .text_size(px(13.))
                .map(|d| {
                    if strong {
                        d.bg(style::accent()).text_color(style::paper())
                    } else {
                        d.text_color(style::muted())
                            .hover(|d| d.bg(style::chip()).text_color(style::ink()))
                    }
                })
                .child(label)
        };
        let step = self.picker.as_ref().map(|p| p.step);
        let done = cx.listener(|v, _, window, cx| {
            let stamp = v.picker.as_ref().map(|p| p.stamp.clone());
            v.apply_date(stamp, window, cx);
        });
        div()
            .flex()
            .justify_between()
            .child(
                button("date-remove", "Remove", false)
                    .on_click(cx.listener(|v, _, window, cx| v.apply_date(None, window, cx))),
            )
            .child(
                div()
                    .flex()
                    .gap_1()
                    .when(step == Some(Step::Time), |d| {
                        d.child(button("no-time", "All day", false).on_click(cx.listener(
                            |v, _, window, cx| {
                                let stamp = v.picker.as_ref().map(|p| with_time(&p.stamp, None));
                                v.apply_date(stamp, window, cx);
                            },
                        )))
                    })
                    .child(button("date-done", "Done", true).on_click(done)),
            )
    }

    /// Under the date being edited: its chip, or the date in the text. A
    /// new planning date opens under the end of its heading's title.
    fn picker_anchor(&self) -> Option<gpui::Point<gpui::Pixels>> {
        use crate::picker::PickTarget;
        let p = self.picker.as_ref()?;
        let PickTarget::Planning { heading, kind } = p.origin else {
            let PickTarget::Atom { block, at } = p.target else {
                return None;
            };
            let (caret, h) = self.layout.caret(Pos::new(block, at))?;
            return Some(self.to_window(caret + point(px(-6.), h + px(4.))));
        };
        let item = self
            .editor
            .planning(heading)
            .and_then(|pl| pl.items.iter().position(|it| it.kind == kind));
        let chip = item.and_then(|n| {
            [heading, heading + 1].into_iter().find_map(|i| {
                let b = self.layout.block(i)?;
                let c = b
                    .chips
                    .iter()
                    .find(|c| c.kind == crate::chips::ChipKind::Planning(n))?;
                Some(point(c.bounds.left(), c.bounds.bottom() + b.top + px(4.)))
            })
        });
        match chip {
            Some(at) => Some(self.to_window(at)),
            None => {
                let end = Pos::new(heading, self.editor.len(heading));
                let (caret, h) = self.layout.caret(end)?;
                Some(self.to_window(caret + point(px(-6.), h + px(4.))))
            }
        }
    }

    pub(crate) fn picker_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.picker.as_ref()?;
        let at = self.picker_anchor()?;
        let body = match p.step {
            Step::Date => {
                Calendar::new("picker-calendar", &p.calendar, palette()).into_any_element()
            }
            Step::Time => Clock::new("picker-clock", &p.clock, palette()).into_any_element(),
            Step::Repeat => self.options(cx).into_any_element(),
        };
        let label: SharedString = crate::dates::label(&p.stamp, today()).into();
        let card = div()
            .id("picker")
            .child(folio_kit::probe("picker"))
            .key_context("FolioPicker")
            .role(Role::Dialog)
            .aria_label(label)
            .on_action(cx.listener(|v, _: &Cancel, window, cx| {
                v.cancel_picker(cx);
                window.focus(&v.focus, cx);
                cx.notify();
            }))
            .track_focus(&p.focus)
            .on_action(cx.listener(|v, _: &crate::Enter, window, cx| {
                let stamp = v.picker.as_ref().map(|p| p.stamp.clone());
                v.apply_date(stamp, window, cx);
            }))
            .on_action(|_: &crate::Up, _, _| {})
            .on_action(|_: &crate::Down, _, _| {})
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
            .border_color(style::faint())
            .rounded(px(10.))
            .shadow_lg()
            .font_family(style::SANS)
            .text_size(px(13.))
            .text_color(style::ink())
            .children(self.kind_row(cx))
            .child(self.tabs(cx))
            // One height for every tab, so the card holds still.
            .child(
                div()
                    .h(px(376.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_2()
                    // Under the calendar, over the clock: the start and end.
                    .when(p.step != Step::Date, |d| d.children(self.ends_row(cx)))
                    .child(body)
                    .when(p.step == Step::Date, |d| d.children(self.ends_row(cx))),
            )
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
