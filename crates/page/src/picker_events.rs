//! What the calendar and the clock tell the picker: a day or a time for
//! the end being edited, and Enter to write the stamp as it stands.
use crate::picker::PickerHost;
use crate::stamp::*;
use gpui::{Context, Entity, Subscription, Window};
use ui_kit::calendar::{CalendarEvent, CalendarState};
use ui_kit::clock::{ClockEvent, ClockState};

pub(crate) fn subscribe<V: PickerHost>(
    calendar: &Entity<CalendarState>,
    clock: &Entity<ClockState>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Vec<Subscription> {
    vec![
        cx.subscribe_in(calendar, window, |page, _, event, window, cx| {
            let (CalendarEvent::Selected(date) | CalendarEvent::Confirmed(date)) = event;
            if let Some(day) = date.start() {
                page.pick_day(day, cx);
            }
            if matches!(event, CalendarEvent::Confirmed(_)) {
                page.apply_current(window, cx);
            }
        }),
        cx.subscribe_in(clock, window, |page, _, event, window, cx| {
            let Some(p) = page.picker().as_ref() else {
                return;
            };
            let (ClockEvent::Changed(t) | ClockEvent::Done(t)) = event;
            let stamp = if p.end {
                with_end_time(&p.stamp, Some(*t))
            } else {
                with_time(&p.stamp, Some(*t))
            };
            // While the dates are reversed, no new time is taken.
            let stamp = match ends_early(&stamp) && stamp != p.base {
                true => p.stamp.clone(),
                false => stamp,
            };
            page.set_stamp(stamp, cx);
            if matches!(event, ClockEvent::Done(_)) {
                page.apply_current(window, cx);
            }
        }),
    ]
}

pub(crate) trait PickerEvents: PickerHost {
    /// A day picked: the end while it is edited, else the start. The next
    /// day picked is the start, and the calendar's cursor goes to it.
    fn pick_day(&mut self, day: chrono::NaiveDate, cx: &mut Context<Self>) {
        let Some(p) = self.picker_mut().as_mut() else {
            return;
        };
        let stamp = match p.end {
            true => with_end_date(&p.stamp, Some(day)),
            false => with_date(&p.stamp, day),
        };
        p.end = false;
        self.set_stamp(stamp, cx);
    }

    /// Write the stamp as edited so far and close the picker.
    fn apply_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let stamp = self.picker().as_ref().map(|p| p.stamp.clone());
        self.apply_date(stamp, window, cx);
    }
}

impl<V: PickerHost> PickerEvents for V {}
