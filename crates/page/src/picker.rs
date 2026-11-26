//! The date picker: typed Org-style dates plus a calendar.
use crate::view::PageView;
use crate::{Cancel, style};
use chrono::NaiveDate;
use folio_doc::{Moment, PlanningKind, Timestamp, When};
use folio_edit::{Pos, read_date::read_date};
use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, anchored, deferred,
    div, point, px,
};
use gpui_base::input::{Input, InputEvent, InputState};
use std::rc::Rc;

/// What the picker edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickTarget {
    /// A stamp of a heading's planning line; set or added on apply.
    Planning { heading: usize, kind: PlanningKind },
    /// A timestamp in text, at a model offset.
    Atom { block: usize, at: usize },
}

pub struct Picker {
    pub target: PickTarget,
    base: Timestamp,
    input: Entity<InputState>,
    /// First day of the month the grid shows.
    shown: NaiveDate,
    preview: Option<Timestamp>,
    _subs: Vec<Subscription>,
}

fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

fn date_of(t: &Timestamp) -> Option<NaiveDate> {
    match &t.when {
        When::At(m) | When::Range(m, _) => Some(m.date),
        When::Diary(_) => None,
    }
}

/// The typed form of a stamp, as the picker's field starts out.
fn typed(t: &Timestamp) -> String {
    let org = folio_org::write_timestamp(t);
    let inner = org.trim_matches(['<', '>', '[', ']']);
    // Drop the day name: it follows from the date.
    let mut parts = inner.split(' ').collect::<Vec<_>>();
    if parts.len() > 1 && parts[1].chars().all(char::is_alphabetic) {
        parts.remove(1);
    }
    parts.join(" ")
}

impl PageView {
    /// Open the picker on item `item` of the planning line at `block`.
    pub(crate) fn pick_date(
        &mut self,
        block: usize,
        item: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(heading) = self.editor.heading_of(block) else {
            return;
        };
        let Some(it) = self
            .editor
            .planning(heading)
            .and_then(|p| p.items.get(item))
        else {
            return;
        };
        let (kind, base) = (it.kind, it.stamp.clone());
        self.open_picker(PickTarget::Planning { heading, kind }, base, window, cx);
    }

    /// Alt+S / Alt+D: schedule the caret's heading or give it a deadline.
    pub(crate) fn pick_planning(
        &mut self,
        kind: PlanningKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(heading) = self.editor.heading_of(self.editor.sel.head.block) else {
            return;
        };
        let existing = self
            .editor
            .planning(heading)
            .and_then(|p| p.items.iter().find(|it| it.kind == kind))
            .map(|it| it.stamp.clone());
        let base = existing.unwrap_or_else(|| new_stamp(kind != PlanningKind::Closed));
        self.open_picker(PickTarget::Planning { heading, kind }, base, window, cx);
    }

    /// Alt+.: insert today's date at the caret and open the picker on it.
    pub(crate) fn insert_date(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.editor.version;
        let at = self.editor.insert_timestamp(new_stamp(true));
        self.changed(before, false, cx);
        self.open_picker(
            PickTarget::Atom {
                block: at.block,
                at: at.offset,
            },
            new_stamp(true),
            window,
            cx,
        );
    }

    /// Open the picker on the timestamp in text at `at`.
    pub(crate) fn pick_atom(&mut self, pos: Pos, window: &mut Window, cx: &mut Context<Self>) {
        let r = self.editor.rich(pos.block);
        let found = r
            .atom_offsets()
            .zip(&r.atoms)
            .find(|(o, _)| *o == pos.offset);
        let Some((
            _,
            folio_doc::Atom {
                kind: folio_doc::AtomKind::Timestamp(t),
                ..
            },
        )) = found
        else {
            return;
        };
        let base = t.clone();
        self.open_picker(
            PickTarget::Atom {
                block: pos.block,
                at: pos.offset,
            },
            base,
            window,
            cx,
        );
    }

    fn open_picker(
        &mut self,
        target: PickTarget,
        base: Timestamp,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(typed(&base)));
        let typed_sub = cx.subscribe_in(&input, window, |page, input, event, window, cx| {
            let Some(p) = page.picker.as_mut() else {
                return;
            };
            let text = input.read(cx).value().to_string();
            p.preview = read_date(&text, &p.base, today());
            match event {
                InputEvent::Change => {
                    if let Some(d) = p.preview.as_ref().and_then(date_of) {
                        p.shown = crate::month::first_of(d);
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    if let Some(stamp) = p.preview.clone() {
                        page.apply_date(Some(stamp), window, cx);
                    }
                }
                _ => {}
            }
        });
        // After the event that opened us: a click would otherwise hand
        // focus back to the page.
        let field = input.clone();
        window.defer(cx, move |window, cx| {
            field.update(cx, |i, cx| i.focus(window, cx))
        });
        self.picker = Some(Picker {
            target,
            preview: Some(base.clone()),
            base: base.clone(),
            shown: crate::month::first_of(date_of(&base).unwrap_or_else(today)),
            input,
            _subs: vec![typed_sub],
        });
        cx.notify();
    }

    /// A day clicked in the grid: keep the typed time and repeats.
    fn picked_day(&mut self, day: NaiveDate, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.picker.as_ref() else {
            return;
        };
        let mut stamp = p.preview.clone().unwrap_or_else(|| p.base.clone());
        match &mut stamp.when {
            When::At(m) => m.date = day,
            when => {
                *when = When::At(Moment {
                    date: day,
                    time: None,
                    until: None,
                })
            }
        }
        self.apply_date(Some(stamp), window, cx);
    }

    /// Write the picked stamp (or remove it) and close the picker.
    pub(crate) fn apply_date(
        &mut self,
        stamp: Option<Timestamp>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(p) = self.picker.take() else { return };
        let before = self.editor.version;
        match (p.target, stamp) {
            (PickTarget::Planning { heading, kind }, stamp) => {
                self.editor.set_planning(heading, kind, stamp)
            }
            (PickTarget::Atom { block, at }, Some(stamp)) => {
                self.editor.set_timestamp(block, at, stamp)
            }
            (PickTarget::Atom { block, at }, None) => self.editor.remove_atom(block, at),
        }
        window.focus(&self.focus, cx);
        self.changed(before, false, cx);
    }

    pub(crate) fn picker_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.picker.as_ref()?;
        let anchor = match p.target {
            PickTarget::Planning { heading, .. } => Pos::new(heading, 0),
            PickTarget::Atom { block, at } => Pos::new(block, at),
        };
        let (caret, h) = self.layout.caret(anchor)?;
        let at = self.to_window(caret + point(px(-6.), h + px(4.)));
        let preview: SharedString = match &p.preview {
            Some(t) => crate::dates::label(t, today()).into(),
            None => "—".into(),
        };
        let card = div()
            .key_context("FolioPicker")
            .on_action(cx.listener(|v, _: &Cancel, window, cx| {
                v.picker = None;
                window.focus(&v.focus, cx);
                cx.notify();
            }))
            .on_action(|_: &crate::Enter, _, _| {})
            .on_action(|_: &crate::Up, _, _| {})
            .on_action(|_: &crate::Down, _, _| {})
            .w(px(300.))
            .p_2()
            .flex()
            .flex_col()
            .gap_2()
            .bg(style::paper())
            .border_1()
            .border_color(style::faint())
            .rounded(px(8.))
            .shadow_md()
            .font_family(style::SANS)
            .text_size(px(13.))
            .text_color(style::ink())
            .child(
                div()
                    .px_2()
                    .py_1()
                    .rounded(px(5.))
                    .border_1()
                    .border_color(style::accent())
                    .child(Input::new(&p.input)),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .px_1()
                    .child(div().text_color(style::muted()).child(preview))
                    .child(
                        div()
                            .id("date-remove")
                            .px_2()
                            .rounded(px(5.))
                            .text_color(style::muted())
                            .hover(|d| d.bg(style::chip()).text_color(style::ink()))
                            .cursor_pointer()
                            .child("⊘")
                            .on_click(
                                cx.listener(|v, _, window, cx| v.apply_date(None, window, cx)),
                            ),
                    ),
            )
            .child({
                let page = cx.entity().downgrade();
                let on_day: crate::month::OnDay = Rc::new(move |day, window, cx| {
                    page.update(cx, |v, cx| v.picked_day(day, window, cx)).ok();
                });
                let page = cx.entity().downgrade();
                let on_month: crate::month::OnMonth = Rc::new(move |delta, _, cx| {
                    page.update(cx, |v, cx| {
                        if let Some(p) = v.picker.as_mut() {
                            p.shown = crate::month::shift(p.shown, delta);
                            cx.notify();
                        }
                    })
                    .ok();
                });
                let picked = p.preview.as_ref().and_then(date_of);
                crate::month::grid("date-month", p.shown, picked, today(), on_day, on_month)
            });
        Some(
            deferred(
                anchored()
                    .position(at)
                    .snap_to_window_with_margin(px(8.))
                    .child(card),
            )
            .into_any_element(),
        )
    }
}

/// Today, without a time: active for agenda dates, inactive for logs.
fn new_stamp(active: bool) -> Timestamp {
    Timestamp {
        active,
        when: When::At(Moment {
            date: today(),
            time: None,
            until: None,
        }),
        repeater: None,
        warning: None,
    }
}
