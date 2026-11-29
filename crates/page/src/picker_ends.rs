//! What the date is, and where it ends.
//!
//! The type is a dropdown in the card's header; what each type means is in
//! its tooltip. An end is an action inside the Date and Time tabs:
//! `+ Add end`, then the end itself, which you click to change or × to drop.
use crate::picker::{PickTarget, Picker, PickerHost, Step};
use crate::stamp::*;
use crate::style;
use chrono::Datelike;
use gpui::{Context, Div, ParentElement, SharedString, Styled, div, px};
use org_model::PlanningKind;
use ui_kit::{Button, Dropdown, Item};

/// A type of date: its name, what it means, and how to set it.
struct Kind {
    id: &'static str,
    name: &'static str,
    about: &'static str,
    to: To,
}

#[derive(Clone, Copy)]
enum To {
    Planning(PlanningKind),
    Active(bool),
}

const HEADING_KINDS: [Kind; 3] = [
    Kind {
        id: "kind-scheduled",
        name: "Scheduled",
        about: "Start on this day; in the agenda until done",
        to: To::Planning(PlanningKind::Scheduled),
    },
    Kind {
        id: "kind-deadline",
        name: "Deadline",
        about: "Due this day; the agenda warns before it",
        to: To::Planning(PlanningKind::Deadline),
    },
    Kind {
        id: "kind-closed",
        name: "Closed",
        about: "When it was done; set by marking it done",
        to: To::Planning(PlanningKind::Closed),
    },
];

const TEXT_KINDS: [Kind; 2] = [
    Kind {
        id: "kind-active",
        name: "Event",
        about: "Happens then; shows in the agenda",
        to: To::Active(true),
    },
    Kind {
        id: "kind-inactive",
        name: "Record",
        about: "Only notes when; stays out of the agenda",
        to: To::Active(false),
    },
];

fn row(name: &'static str) -> Div {
    div().w_full().flex().items_center().gap_1().child(
        div()
            .w(px(56.))
            .text_size(px(12.))
            .text_color(style::ink())
            .child(name),
    )
}

fn kinds(target: PickTarget) -> &'static [Kind] {
    match target {
        PickTarget::Planning { .. } => &HEADING_KINDS,
        _ => &TEXT_KINDS,
    }
}

fn current_kind(p: &Picker) -> Option<usize> {
    kinds(p.target).iter().position(|k| match (k.to, p.target) {
        (To::Planning(want), PickTarget::Planning { kind, .. }) => want == kind,
        (To::Active(a), PickTarget::Atom { .. } | PickTarget::Source { .. }) => a == p.stamp.active,
        _ => false,
    })
}

fn day(d: chrono::NaiveDate) -> String {
    let f = if d.year() == crate::picker::today().year() {
        "%a %-d %b"
    } else {
        "%-d %b %Y"
    };
    d.format(f).to_string()
}

fn time(t: chrono::NaiveTime) -> String {
    t.format("%H:%M").to_string()
}

pub(crate) trait PickerEnds: PickerHost {
    /// The header: the type as a dropdown.
    fn kind_row(&self, cx: &mut Context<Self>) -> Option<Div> {
        let p = self.picker().as_ref()?;
        let current = current_kind(p)?;
        let mut list = Dropdown::new("kind", "Type", style::palette()).current(current);
        for k in kinds(p.target) {
            list = list.item(Item {
                id: k.id.into(),
                label: k.name.into(),
                about: Some(k.about.into()),
                tint: None,
            });
        }
        let list = list.on_pick(cx.listener(|v, n: &usize, window, cx| {
            let Some(p) = v.picker().as_ref() else { return };
            let Some(k) = kinds(p.target).get(*n) else {
                return;
            };
            match k.to {
                To::Planning(kind) => v.set_kind(kind, cx),
                To::Active(active) => {
                    let mut stamp = p.stamp.clone();
                    stamp.active = active;
                    v.set_stamp(stamp, cx);
                }
            }
            v.focus_step(window, cx);
        }));
        Some(div().flex().items_center().child(list))
    }

    /// Under the calendar or over the clock: the start and the end, the
    /// end an action until it is set. A heading's planning date is one
    /// day, so it has no end date; any date can have an end time.
    fn ends_row(&self, cx: &mut Context<Self>) -> Option<Div> {
        let p = self.picker().as_ref()?;
        let (start, end, add, pick) = match p.step {
            Step::Date if !matches!(p.target, PickTarget::Planning { .. }) => (
                date_of(&p.stamp).map(day),
                end_date(&p.stamp).map(day),
                "+ Add end date",
                "Last day",
            ),
            Step::Time => (
                time_of(&p.stamp).map(time),
                end_time(&p.stamp).map(time),
                "+ Add end time",
                "End time",
            ),
            _ => return None,
        };
        let pal = style::palette();
        let edit_end = cx.listener(|v, _, window, cx| {
            v.edit_end(true, cx);
            v.focus_step(window, cx);
        });
        if end.is_none() && !p.end {
            let waits = p.step == Step::Time && start.is_none();
            let add = Button::new("edit-end", add, pal)
                .disabled(waits)
                .about(if waits {
                    "Set a time first"
                } else {
                    "Give it an end"
                })
                .on_click(edit_end);
            return Some(div().w_full().flex().child(add));
        }
        let start: SharedString = start.unwrap_or_else(|| "—".into()).into();
        let start = Button::new("edit-start", start.clone(), pal)
            .on(!p.end)
            .label(format!("Starts {start}"))
            .on_click(cx.listener(|v, _, window, cx| {
                v.edit_end(false, cx);
                v.focus_step(window, cx);
            }));
        let ends = match end {
            Some(e) => div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    Button::new("edit-end", e.clone(), pal)
                        .on(p.end)
                        .label(format!("Ends {e}"))
                        .on_click(edit_end),
                )
                .child(
                    Button::new("end-clear", "×", pal)
                        .label("Remove the end")
                        .about("Remove the end")
                        .on_click(cx.listener(|v, _, window, cx| {
                            v.clear_end(cx);
                            v.focus_step(window, cx);
                        })),
                ),
            None => div().child(
                Button::new("edit-end", pick, pal)
                    .on(true)
                    .on_click(edit_end),
            ),
        };
        Some(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(row("Starts").child(start))
                .child(row("Ends").child(ends)),
        )
    }
}

impl<V: PickerHost> PickerEnds for V {}
