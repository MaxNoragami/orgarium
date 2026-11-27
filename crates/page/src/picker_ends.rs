//! What the date is, and where it ends.
//!
//! The type is a dropdown in the card's header, each choice saying what it
//! means. An end is an action inside the Date and Time tabs: `+ Add end`,
//! then the end itself, which you click to change or × to drop.
use crate::picker::{PickTarget, Step};
use crate::stamp::*;
use crate::style;
use crate::view::PageView;
use chrono::Datelike;
use folio_doc::PlanningKind;
use gpui::{
    Context, Div, InteractiveElement, ParentElement, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};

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

/// A small text button: an action, or a value to click and change.
fn action(id: &'static str, label: SharedString, strong: bool) -> Stateful<Div> {
    div()
        .id(id)
        .child(folio_kit::probe(id))
        .role(Role::Button)
        .aria_label(label.clone())
        .px_2()
        .py(px(3.))
        .rounded(px(5.))
        .cursor_pointer()
        .text_size(px(13.))
        .map(|d| {
            if strong {
                d.text_color(style::ink()).bg(style::chip())
            } else {
                d.text_color(style::accent())
            }
        })
        .hover(|d| d.bg(style::chip()))
        .child(label)
}

fn row(name: &'static str) -> Div {
    div().w_full().flex().items_center().gap_1().child(
        div()
            .w(px(56.))
            .text_size(px(12.))
            .text_color(style::muted())
            .child(name),
    )
}

impl PageView {
    fn kinds(&self) -> &'static [Kind] {
        match self.picker.as_ref().map(|p| p.target) {
            Some(PickTarget::Planning { .. }) => &HEADING_KINDS,
            _ => &TEXT_KINDS,
        }
    }

    fn current_kind(&self) -> Option<&'static Kind> {
        let p = self.picker.as_ref()?;
        self.kinds().iter().find(|k| match (k.to, p.target) {
            (To::Planning(want), PickTarget::Planning { kind, .. }) => want == kind,
            (To::Active(a), PickTarget::Atom { .. }) => a == p.stamp.active,
            _ => false,
        })
    }

    /// The header: the type as a dropdown, with what it means.
    pub(crate) fn kind_row(&self, cx: &mut Context<Self>) -> Option<Div> {
        let p = self.picker.as_ref()?;
        let current = self.current_kind()?;
        let open = p.kind_open;
        let button = div()
            .id("kind")
            .child(folio_kit::probe("kind"))
            .role(Role::ComboBox)
            .aria_label(format!("Type: {}", current.name))
            .px_2()
            .py(px(3.))
            .rounded(px(6.))
            .cursor_pointer()
            .text_size(px(14.))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(style::ink())
            .hover(|d| d.bg(style::chip()))
            .when(open, |d| d.bg(style::chip()))
            .child(format!("{} ▾", current.name))
            .on_click(cx.listener(|v, _, _, cx| {
                if let Some(p) = v.picker.as_mut() {
                    p.kind_open = !p.kind_open;
                    cx.notify();
                }
            }));
        let head = div().flex().items_center().gap_2().child(button).child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(12.))
                .text_color(style::muted())
                .child(current.about),
        );
        let list = open.then(|| {
            div()
                .flex()
                .flex_col()
                .p(px(3.))
                .rounded(px(8.))
                .bg(style::chip())
                .children(self.kinds().iter().map(|k| {
                    let to = k.to;
                    let on = std::ptr::eq(k, current);
                    div()
                        .id(k.id)
                        .child(folio_kit::probe(k.id))
                        .role(Role::MenuItemRadio)
                        .aria_label(k.name)
                        .px_2()
                        .py(px(4.))
                        .rounded(px(5.))
                        .cursor_pointer()
                        .when(on, |d| d.bg(style::paper()))
                        .hover(|d| d.bg(style::paper()))
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(if on { style::accent() } else { style::ink() })
                                .child(k.name),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(style::muted())
                                .child(k.about),
                        )
                        .on_click(cx.listener(move |v, _, _, cx| {
                            match to {
                                To::Planning(kind) => v.set_kind(kind, cx),
                                To::Active(active) => {
                                    if let Some(p) = v.picker.as_ref() {
                                        let mut stamp = p.stamp.clone();
                                        stamp.active = active;
                                        v.set_stamp(stamp, cx);
                                    }
                                }
                            }
                            if let Some(p) = v.picker.as_mut() {
                                p.kind_open = false;
                            }
                            cx.notify();
                        }))
                }))
        });
        Some(div().flex().flex_col().gap_1().child(head).children(list))
    }

    /// Under the calendar or over the clock: the start and the end, the
    /// end an action until it is set. A heading's planning date is one
    /// day, so it has no end date; any date can have an end time.
    pub(crate) fn ends_row(&self, cx: &mut Context<Self>) -> Option<Div> {
        let p = self.picker.as_ref()?;
        let year = crate::picker::today().year();
        let day = |d: chrono::NaiveDate| {
            let f = if d.year() == year {
                "%a %-d %b"
            } else {
                "%-d %b %Y"
            };
            d.format(f).to_string()
        };
        let time = |t: chrono::NaiveTime| t.format("%H:%M").to_string();
        let (start, end, add) = match p.step {
            Step::Date if matches!(p.target, PickTarget::Atom { .. }) => (
                date_of(&p.stamp).map(day),
                end_date(&p.stamp).map(day),
                "+ Add end date",
            ),
            Step::Time => (
                time_of(&p.stamp).map(time),
                end_time(&p.stamp).map(time),
                "+ Add end time",
            ),
            _ => return None,
        };
        // An end time waits for a start time.
        if p.step == Step::Time && start.is_none() {
            return Some(
                row("Ends").child(
                    div()
                        .text_size(px(12.))
                        .text_color(style::faint())
                        .child("Set a time first"),
                ),
            );
        }
        let has_end = end.is_some();
        let start = action(
            "edit-start",
            start.unwrap_or_else(|| "—".into()).into(),
            !p.end && has_end,
        )
        .on_click(cx.listener(|v, _, window, cx| {
            v.edit_end(false, cx);
            v.focus_step(window, cx);
        }));
        let ends =
            match end {
                Some(e) => div()
                    .flex()
                    .items_center()
                    .child(action("edit-end", e.into(), p.end).on_click(cx.listener(
                        |v, _, window, cx| {
                            v.edit_end(true, cx);
                            v.focus_step(window, cx);
                        },
                    )))
                    .child(
                        action("end-clear", "×".into(), false)
                            .text_color(style::muted())
                            .on_click(cx.listener(|v, _, window, cx| {
                                v.clear_end(cx);
                                v.focus_step(window, cx);
                            })),
                    ),
                None if p.end => div().text_size(px(12.)).text_color(style::muted()).child(
                    if p.step == Step::Date {
                        "Pick the last day"
                    } else {
                        "Pick the end time"
                    },
                ),
                None => div().child(action("edit-end", add.into(), false).on_click(cx.listener(
                    |v, _, window, cx| {
                        v.edit_end(true, cx);
                        v.focus_step(window, cx);
                    },
                ))),
            };
        Some(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(2.))
                .when(has_end || p.end, |d| d.child(row("Starts").child(start)))
                .child(row("Ends").child(ends)),
        )
    }
}
