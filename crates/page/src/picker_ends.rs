//! The picker's choices about what the date is: a deadline or a scheduled
//! day, and where it ends, for events that run from a start to an end.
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

/// One half of a two-way switch.
fn half(id: &'static str, label: SharedString, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(|| id.into())
        .role(Role::RadioButton)
        .aria_label(label.clone())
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
                    .shadow_sm()
                    .text_color(style::accent())
                    .font_weight(gpui::FontWeight::MEDIUM)
            } else {
                d.text_color(style::muted())
                    .hover(|d| d.text_color(style::ink()))
            }
        })
        .child(label)
}

fn track() -> Div {
    div()
        .flex()
        .items_center()
        .p(px(2.))
        .rounded(px(7.))
        .bg(style::chip())
}

impl PageView {
    /// What the date is. Under a heading: Scheduled, Deadline or Closed.
    /// In text: an active date, which shows in the agenda, or an inactive
    /// one, which only records when.
    pub(crate) fn kind_row(&self, cx: &mut Context<Self>) -> Option<Div> {
        let p = self.picker.as_ref()?;
        let row = match p.target {
            PickTarget::Planning { kind, .. } => {
                let pick = |id, label: &'static str, to: PlanningKind| {
                    half(id, label.into(), kind == to)
                        .on_click(cx.listener(move |v, _, _, cx| v.set_kind(to, cx)))
                };
                track()
                    .child(pick("kind-scheduled", "Scheduled", PlanningKind::Scheduled))
                    .child(pick("kind-deadline", "Deadline", PlanningKind::Deadline))
                    .child(pick("kind-closed", "Closed", PlanningKind::Closed))
            }
            PickTarget::Atom { .. } => {
                let active = p.stamp.active;
                let pick = |id, label: &'static str, to: bool| {
                    half(id, label.into(), active == to).on_click(cx.listener(
                        move |v, _, _, cx| {
                            if let Some(p) = v.picker.as_ref() {
                                let mut stamp = p.stamp.clone();
                                stamp.active = to;
                                v.set_stamp(stamp, cx);
                            }
                        },
                    ))
                };
                track()
                    .child(pick("kind-active", "Active · in agenda", true))
                    .child(pick("kind-inactive", "Inactive · a record", false))
            }
        };
        Some(row)
    }

    /// Starts / Ends above the calendar or the clock. A heading's planning
    /// date is one day, so it has no end date; any date can have an end
    /// time.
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
        let (start, end) = match p.step {
            Step::Date if matches!(p.target, PickTarget::Atom { .. }) => {
                (date_of(&p.stamp).map(day), end_date(&p.stamp).map(day))
            }
            Step::Time => (time_of(&p.stamp).map(time), end_time(&p.stamp).map(time)),
            _ => return None,
        };
        let has_end = end.is_some();
        // An end time waits for a start time.
        let can_end = p.step != Step::Time || start.is_some();
        let start: SharedString = format!("Starts {}", start.unwrap_or_else(|| "—".into())).into();
        let end: SharedString = match end {
            Some(e) => format!("Ends {e}").into(),
            None => "Add end".into(),
        };
        let clear = div()
            .id("end-clear")
            .debug_selector(|| "end-clear".into())
            .role(Role::Button)
            .aria_label("Remove the end")
            .px_2()
            .rounded(px(5.))
            .cursor_pointer()
            .text_color(style::muted())
            .hover(|d| d.text_color(style::ink()))
            .child("×")
            .on_click(cx.listener(|v, _, window, cx| {
                v.clear_end(cx);
                v.focus_step(window, cx);
            }));
        Some(
            track()
                .w_full()
                .child(half("edit-start", start, !p.end).on_click(cx.listener(
                    |v, _, window, cx| {
                        v.edit_end(false, cx);
                        v.focus_step(window, cx);
                    },
                )))
                .child(
                    half("edit-end", end, p.end)
                        .when(!can_end, |d| d.opacity(0.4).cursor_default())
                        .on_click(cx.listener(|v, _, window, cx| {
                            v.edit_end(true, cx);
                            v.focus_step(window, cx);
                        })),
                )
                .when(has_end, |d| d.child(clear)),
        )
    }
}
