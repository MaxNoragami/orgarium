//! The date picker: tabs for the date (a calendar), the time (a clock
//! face) and repeat and reminder options. [`PickState`] holds what it
//! shows and every rule; this file opens it, sends it actions, and writes
//! what it returns. Typed dates belong in the text itself.
mod days;
mod limits;
#[cfg(test)]
mod oracle;
#[cfg(test)]
mod oracle_days;
#[cfg(test)]
mod props;
mod rows;
pub(crate) mod stamp;
mod state;
mod view;

pub use state::{Action, Kind, Outcome, PickState, Tab};

use crate::view::TextPage;
use chrono::NaiveDate;
use gpui::{Context, FocusHandle, Subscription, Window};
use org_model::{BlockKind, Timestamp};

/// What the picker edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickTarget {
    /// A stamp of a heading's planning line; set or added on apply.
    Planning {
        heading: usize,
        kind: org_model::PlanningKind,
    },
    /// A timestamp's byte offsets on the source-first page; an empty range
    /// inserts a new date there.
    Source { start: usize, end: usize },
}

pub struct Picker {
    /// Where the date is, as opened; the type to write is in the state.
    pub target: PickTarget,
    /// The note's revision when the picker opened; its target holds offsets into that text.
    pub revision: u64,
    pub state: PickState,
    /// The card, for the keyboard on the repeat tab, and the calendar and clock.
    pub(crate) focus: FocusHandle,
    pub(crate) calendar: FocusHandle,
    pub(crate) clock: FocusHandle,
    /// The Done button, which takes the keys after All day.
    pub(crate) done: FocusHandle,
    /// The window going inactive and the calendar losing the keys, each
    /// of which lets go of a press on the days.
    _watch: [Subscription; 2],
}

pub fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

impl TextPage {
    /// Open the picker on `base` at `target`. A target with no date yet,
    /// such as a planning item the heading lacks, is written on Done even
    /// unchanged.
    pub(crate) fn open_picker(
        &mut self,
        target: PickTarget,
        base: Timestamp,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (kind, new, taken) = match target {
            PickTarget::Planning { heading, kind } => {
                let has = self.planning_kinds(heading);
                let taken = has.iter().copied().filter(|k| *k != kind).collect();
                (Kind::Planning(kind), !has.contains(&kind), taken)
            }
            PickTarget::Source { start, end } => (Kind::Text, start == end, Vec::new()),
        };
        let calendar = cx.focus_handle();
        let focus = calendar.clone();
        window.defer(cx, move |window, cx| window.focus(&focus, cx));
        let cancel = Action::Calendar(ui_kit::calendar::CalendarEvent::Cancel);
        let watch = [
            cx.observe_window_activation(window, move |v, window, cx| {
                if !window.is_window_active() {
                    v.pick(cancel, window, cx);
                }
            }),
            cx.on_focus_out(&calendar, window, move |v, _, window, cx| {
                v.pick(cancel, window, cx)
            }),
        ];
        self.picker = Some(Picker {
            target,
            revision: self.editor.note.revision(),
            state: PickState::new(base, kind, new, today()).taking(taken),
            focus: cx.focus_handle(),
            calendar,
            clock: cx.focus_handle(),
            done: cx.focus_handle(),
            _watch: watch,
        });
        self.sync_overlay(cx);
        cx.notify();
    }

    /// The planning types heading `h` has.
    fn planning_kinds(&self, h: usize) -> Vec<org_model::PlanningKind> {
        match self.editor.note.block(h + 1) {
            Some((b, _)) => match &b.kind {
                BlockKind::Planning(p) => p.items.iter().map(|it| it.kind).collect(),
                _ => Vec::new(),
            },
            None => Vec::new(),
        }
    }

    /// Apply `a` to the open picker, then keep it open, close it, or write.
    pub(crate) fn pick(&mut self, a: Action, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.picker.as_mut() else {
            return;
        };
        let tab = p.state.tab;
        match p.state.apply(&a) {
            Outcome::Open => {
                let refocus = matches!(
                    a,
                    Action::Tab(_)
                        | Action::EditEnd(_)
                        | Action::RemoveEnd
                        | Action::Planning(_)
                        | Action::Active(_)
                );
                if a == Action::AllDay {
                    window.focus(&p.done.clone(), cx);
                } else if refocus || p.state.tab != tab {
                    self.focus_step(window, cx);
                }
                cx.notify();
            }
            Outcome::Close => self.close_picker(None, window, cx),
            Outcome::Write(stamp) => self.close_picker(Some(stamp), window, cx),
        }
    }

    /// A press outside the card.
    pub(crate) fn dismiss_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pick(Action::Outside, window, cx);
    }

    /// Close the picker, writing `write` if given and the text is still
    /// the one it opened on. The page keeps its scroll position.
    fn close_picker(
        &mut self,
        write: Option<Option<Timestamp>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(p) = self.picker.take() else { return };
        self.sync_overlay(cx);
        window.focus(&self.focus, cx);
        let Some(stamp) = write.filter(|_| p.revision == self.editor.note.revision()) else {
            return cx.notify();
        };
        let to = p.state.kind;
        self.edit(cx, |e| match (p.target, to) {
            (PickTarget::Source { start, end }, _) => e.set_date(start..end, stamp.as_ref()),
            (PickTarget::Planning { heading, kind }, Kind::Planning(to)) => match stamp {
                Some(s) if kind != to => e.retag_planning(heading, kind, to, &s),
                stamp => e.set_planning(heading, kind, stamp),
            },
            _ => {}
        });
        self.follow = false;
    }

    /// Give the keyboard to the tab's control.
    pub(crate) fn focus_step(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.picker.as_ref() else {
            return;
        };
        let focus = match p.state.tab {
            Tab::Date => &p.calendar,
            Tab::Time => &p.clock,
            Tab::Repeat => &p.focus,
        };
        window.focus(&focus.clone(), cx);
    }
}
