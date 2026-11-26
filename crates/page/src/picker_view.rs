//! The picker's card: typed field, date and time tabs, the calendar or the
//! clock, repeat and reminder choices, and Remove / Done.
use crate::picker::{Step, date_of, time_of, today, with_time};
use crate::view::PageView;
use crate::{Cancel, style};
use folio_doc::{RepeatKind, Repeater, Timestamp, Unit, Warning};
use folio_edit::Pos;
use folio_kit::{Palette, calendar::Calendar, clock::Clock};
use gpui::{
    AnyElement, ClickEvent, Context, Div, InteractiveElement, IntoElement, ParentElement, Role,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Window, anchored, deferred, div,
    point, prelude::FluentBuilder, px,
};
use gpui_base::input::Input;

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
        .debug_selector(|| id.to_string())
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

impl PageView {
    /// Change the stamp with `f` from a control in the card.
    fn tweak(
        &self,
        f: impl Fn(&mut Timestamp) + 'static,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static {
        cx.listener(move |v, _: &ClickEvent, window, cx| {
            let Some(p) = v.picker.as_ref() else { return };
            let mut stamp = p.stamp.clone();
            f(&mut stamp);
            v.set_stamp(stamp, true, window, cx);
        })
    }

    fn tabs(&self, cx: &mut Context<Self>) -> Div {
        let Some(p) = self.picker.as_ref() else {
            return div();
        };
        let date: SharedString = date_of(&p.stamp)
            .map_or("Date".into(), |d| d.format("%a %-d %b %Y").to_string())
            .into();
        let time: SharedString = time_of(&p.stamp)
            .map_or("Add time".into(), |t| t.format("%H:%M").to_string())
            .into();
        let tab = |id: &'static str, label: SharedString, step: Step| {
            let on = p.step == step;
            div()
                .id(id)
                .debug_selector(|| id.into())
                .role(Role::Tab)
                .aria_label(label.clone())
                .flex_1()
                .flex_basis(px(0.))
                .py_1()
                .flex()
                .justify_center()
                .rounded(px(6.))
                .cursor_pointer()
                .text_size(px(13.))
                .font_weight(gpui::FontWeight::MEDIUM)
                .map(|d| {
                    if on {
                        d.bg(style::chip()).text_color(style::accent())
                    } else {
                        d.text_color(style::muted())
                            .hover(|d| d.text_color(style::ink()))
                    }
                })
                .child(label)
                .on_click(cx.listener(move |v, _, window, cx| v.show_step(step, window, cx)))
        };
        let repeat: SharedString = match p.stamp.repeater {
            Some(r) => crate::dates::repeat(&r),
            None if p.stamp.warning.is_some() => "Remind".into(),
            None => "Repeat".into(),
        }
        .into();
        div()
            .flex()
            .gap_1()
            .child(tab("picker-date", date, Step::Date))
            .child(tab("picker-time", time, Step::Time))
            .child(tab("picker-repeat", repeat, Step::Repeat))
    }

    fn options(&self, cx: &mut Context<Self>) -> Div {
        let Some(p) = self.picker.as_ref() else {
            return div();
        };
        let rep = p.stamp.repeater;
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
            let label = crate::dates::repeat(&r);
            items.push(choice("repeat-custom".into(), &label, label.clone(), true));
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
            let label = format!("{}{}", w.value, w.unit.as_char());
            items.push(choice("warn-custom".into(), &label, label.clone(), true));
        }
        let remind = row("Remind", items);
        let active = p.stamp.active;
        let kind = row(
            "Shows",
            vec![
                choice(
                    "active".into(),
                    "In agenda",
                    "Active date <…>".into(),
                    active,
                )
                .on_click(self.tweak(|t| t.active = true, cx)),
                choice(
                    "inactive".into(),
                    "Log only",
                    "Inactive date […]".into(),
                    !active,
                )
                .on_click(self.tweak(|t| t.active = false, cx)),
            ],
        );
        div()
            .w_full()
            .pt_2()
            .flex()
            .flex_col()
            .gap_3()
            .child(repeat)
            .children(kinds)
            .child(remind)
            .child(kind)
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let button = |id: &'static str, label: &'static str, strong: bool| {
            div()
                .id(id)
                .debug_selector(|| id.into())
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

    pub(crate) fn picker_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.picker.as_ref()?;
        let anchor = match p.target {
            crate::picker::PickTarget::Planning { heading, .. } => Pos::new(heading, 0),
            crate::picker::PickTarget::Atom { block, at } => Pos::new(block, at),
        };
        let (caret, h) = self.layout.caret(anchor)?;
        let at = self.to_window(caret + point(px(-6.), h + px(4.)));
        let body = match p.step {
            Step::Date => {
                Calendar::new("picker-calendar", &p.calendar, palette()).into_any_element()
            }
            Step::Time => Clock::new("picker-clock", &p.clock, palette()).into_any_element(),
            Step::Repeat => self.options(cx).into_any_element(),
        };
        let hint = (!p.typed_ok).then(|| {
            div()
                .px_1()
                .text_size(px(12.))
                .text_color(style::muted())
                .child("Not a date yet; keep typing")
        });
        let label: SharedString = crate::dates::label(&p.stamp, today()).into();
        let card = div()
            .id("picker")
            .key_context("FolioPicker")
            .role(Role::Dialog)
            .aria_label(label)
            .on_action(cx.listener(|v, _: &Cancel, window, cx| {
                v.picker = None;
                window.focus(&v.focus, cx);
                cx.notify();
            }))
            .on_action(|_: &crate::Enter, _, _| {})
            .on_action(|_: &crate::Up, _, _| {})
            .on_action(|_: &crate::Down, _, _| {})
            .on_action(cx.listener(|_, _: &crate::Indent, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &crate::Outdent, window, cx| window.focus_prev(cx)))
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
            .child(
                div()
                    .px_2()
                    .py_1()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(if p.typed_ok {
                        style::accent()
                    } else {
                        style::muted()
                    })
                    .child(Input::new(&p.input)),
            )
            .children(hint)
            .child(self.tabs(cx))
            // One height for every tab, so the card holds still.
            .child(div().h(px(300.)).flex().justify_center().child(body))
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
