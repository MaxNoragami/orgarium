//! Keys for a heading's state, priority, tags, dates, and level, for the checkbox at the caret, and Page Up and Page Down.
use super::rows::Spot;
use super::view::TextPage;
use crate::picker::{PickTarget, today};
use crate::*;
use gpui::{Context, InteractiveElement, Window, point, px};
use org_model::{BlockKind, Moment, PlanningKind, Timestamp, When};
use org_text::{TextEditor, Widget};

/// The clock as a moment, for `CLOSED:`.
pub(crate) fn now() -> Moment {
    let now = chrono::Local::now().naive_local();
    Moment {
        date: now.date(),
        time: Some(now.time()),
        until: None,
    }
}

/// Today as a new date: active, with no time.
fn new_stamp() -> Timestamp {
    Timestamp {
        active: true,
        when: When::At(Moment {
            date: today(),
            time: None,
            until: None,
        }),
        repeater: None,
        warning: None,
    }
}

type Handler = fn(&mut TextPage, &mut Window, &mut Context<TextPage>);

fn bind<A: gpui::Action>(el: gpui::Div, cx: &mut Context<TextPage>, f: Handler) -> gpui::Div {
    el.on_action(cx.listener(move |v, _: &A, w, c| f(v, w, c)))
}

impl TextPage {
    /// The heading keys, the checkbox key, and Page Up and Page Down.
    pub(crate) fn command_keys(el: gpui::Div, cx: &mut Context<Self>) -> gpui::Div {
        use PlanningKind::{Deadline, Scheduled};
        let el = bind::<CycleTodo>(el, cx, |v, _, c| {
            v.on_heading(c, |e, h| e.cycle_todo(h, true, now()))
        });
        let el = bind::<CycleTodoBack>(el, cx, |v, _, c| {
            v.on_heading(c, |e, h| e.cycle_todo(h, false, now()))
        });
        let el = bind::<PriorityUp>(el, cx, |v, _, c| v.priority_key(true, c));
        let el = bind::<PriorityDown>(el, cx, |v, _, c| v.priority_key(false, c));
        let el = bind::<EditTags>(el, cx, |v, _, c| v.edit_tags(c));
        let el = bind::<ScheduleDate>(el, cx, |v, w, c| v.pick_planning(Scheduled, w, c));
        let el = bind::<DeadlineDate>(el, cx, |v, w, c| v.pick_planning(Deadline, w, c));
        let el = bind::<InsertDate>(el, cx, |v, w, c| v.insert_date(w, c));
        let el = bind::<ToggleCheckbox>(el, cx, |v, _, c| {
            v.edit_at_caret(c, |e| _ = e.toggle_checkbox_at_caret())
        });
        let el = bind::<DemoteSubtree>(el, cx, |v, _, c| _ = v.shift_level(true, true, c));
        let el = bind::<PromoteSubtree>(el, cx, |v, _, c| _ = v.shift_level(false, true, c));
        let el = bind::<PageUp>(el, cx, |v, _, c| v.page(false, false, c));
        let el = bind::<PageDown>(el, cx, |v, _, c| v.page(true, false, c));
        let el = bind::<SelectPageUp>(el, cx, |v, _, c| v.page(false, true, c));
        bind::<SelectPageDown>(el, cx, |v, _, c| v.page(true, true, c))
    }

    /// Run `f` on the heading the caret is under, as one edit.
    fn on_heading(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut TextEditor, usize)) {
        if let Some(h) = self.editor.heading_at_caret() {
            self.edit_at_caret(cx, |e| f(e, h));
        }
    }

    /// A priority key: pressed again with no other key or mouse press between, as the keystrokes observed count them, a heading without a priority goes to the lowest or highest, as Org's repeated command does.
    fn priority_key(&mut self, up: bool, cx: &mut Context<Self>) {
        let again = self
            .last_priority_key
            .is_some_and(|(u, at)| u == up && at + 1 == self.inputs);
        self.on_heading(cx, |e, h| _ = e.shift_priority(h, up, again));
        self.last_priority_key = Some((up, self.inputs));
    }

    /// One level deeper or higher for the heading on the caret's line, or its subtree; false off a heading line.
    pub(crate) fn shift_level(
        &mut self,
        demote: bool,
        subtree: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(h) = self.editor.heading_line_at_caret() else {
            return false;
        };
        self.edit_at_caret(cx, |e| _ = e.shift_level(h, demote, subtree));
        true
    }

    /// The tags of the heading the caret is under, open as text with the caret in the last one, as a click on a tag opens them.
    fn edit_tags(&mut self, cx: &mut Context<Self>) {
        if self.has_overlay() {
            return;
        }
        let at = self
            .editor
            .heading_at_caret()
            .and_then(|h| self.editor.tags_caret(h));
        if let Some(at) = at {
            self.set_caret(at, cx);
        }
    }

    /// On a heading's line or its planning line, open its scheduled date or deadline in the picker, a new one if it has none; elsewhere insert a date at the caret.
    fn pick_planning(&mut self, kind: PlanningKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_overlay() {
            return;
        }
        let here = self.editor.note.block_holding(self.editor.sel.head);
        let planning = |i: usize| match self.editor.note.doc().blocks.get(i).map(|b| &b.kind) {
            Some(BlockKind::Planning(p)) => Some(p.items.clone()),
            _ => None,
        };
        let on_heading = here.is_some_and(|i| {
            planning(i).is_some()
                || matches!(self.editor.note.doc().blocks[i].kind, BlockKind::Heading(_))
        });
        let Some(h) = self.editor.heading_at_caret().filter(|_| on_heading) else {
            return self.insert_date(window, cx);
        };
        let existing = planning(h + 1)
            .and_then(|items| items.into_iter().find(|it| it.kind == kind))
            .map(|it| it.stamp);
        if let Some((p, h)) = self.layout.caret_at(self.head()) {
            self.picker_anchor = point(p.x, p.y + h + px(4.));
        }
        let target = PickTarget::Planning { heading: h, kind };
        self.open_picker(target, existing.unwrap_or_else(new_stamp), window, cx);
    }

    /// Insert a date at the caret through the picker: Done writes it, Escape writes nothing. In or beside a date or a planning item, open that date in the picker.
    fn insert_date(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_overlay() {
            return;
        }
        let head = self.editor.sel.head;
        let found = (self.editor.date_at(head)).filter(|_| self.editor.sel.is_empty());
        let picked = found.and_then(|(date, w)| match w {
            Widget::Date(stamp) => Some((
                PickTarget::Source {
                    start: date.start,
                    end: date.end,
                },
                stamp,
            )),
            Widget::Planning(kind, stamp, _) => {
                let heading = self
                    .editor
                    .heading_of(self.editor.note.block_holding(date.start)?)?;
                Some((PickTarget::Planning { heading, kind }, stamp))
            }
            _ => None,
        });
        let Some((target, stamp)) = picked else {
            return self.insert_date_at(head, window, cx);
        };
        if let Some((p, h)) = self.layout.caret_at(self.head()) {
            self.picker_anchor = point(p.x, p.y + h + px(4.));
        }
        self.open_picker(target, stamp, window, cx);
    }

    /// Page Up and Page Down: the caret a page up or down at its column, and the page scrolled with it.
    fn page(&mut self, down: bool, extend: bool, cx: &mut Context<Self>) {
        let Some((p, h)) = self.layout.caret_at(self.head()) else {
            return;
        };
        let jump = (self.bounds.size.height - px(60.)).max(px(40.));
        let goal = self.goal_x.unwrap_or(p.x);
        let y = if down {
            p.y + h / 2. + jump
        } else {
            p.y + h / 2. - jump
        };
        let to = match (down, y) {
            (false, y) if y < px(0.) => Spot::at(0),
            (true, y) if y > self.layout.height => Spot::at(self.text().len()),
            (_, y) => self.layout.hit_spot(point(goal, y)),
        };
        self.scroll = (self.scroll + if down { jump } else { -jump }).max(px(0.));
        self.goal_x = Some(goal);
        self.move_to(to, extend, true, cx);
    }
}
