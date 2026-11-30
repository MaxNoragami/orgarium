//! Complete, edit and follow links in the source page.
use super::notes::matches;
use super::view::TextPage;
use crate::style::card;
use crate::{
    Cancel, Down, EditLink, Enter, Indent, LineBreak, NoteRef, OpenLink, Outdent, PageEvent,
    RemoveLink, Up, style,
};
use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Pixels, Point, Styled, Subscription, Window, anchored, deferred, div, point,
    prelude::FluentBuilder, px,
};
use gpui_base::input::{Input, InputEvent, InputState};
use org_text::LinkEdit;
use ui_kit::Button;

#[derive(Default)]
pub(crate) struct Links {
    notes: Vec<NoteRef>,
    completion: Option<Completion>,
    dismissed: Option<usize>,
    field: Option<Field>,
}

struct Completion {
    start: usize,
    choices: Vec<usize>,
    selected: usize,
}

struct Field {
    input: Entity<InputState>,
    _events: Subscription,
}

impl TextPage {
    /// The notes `[[` completion offers, leaving out those whose target a link cannot hold.
    pub fn set_notes(&mut self, mut notes: Vec<NoteRef>, cx: &mut Context<Self>) {
        notes.retain(|n| org_text::valid_target(&n.target));
        self.links.notes = notes;
        self.update_links();
        cx.notify();
    }

    /// Whether a menu, the date picker, the edit menu, or the link field is open: something that holds a choice or a draft outside the text.
    pub fn has_overlay(&self) -> bool {
        self.menu.is_some()
            || self.picker.is_some()
            || self.context.is_some()
            || self.links.field.is_some()
    }

    /// Whether `[[` completion is offered (for tests and tools).
    pub fn is_completing(&self) -> bool {
        self.links.completion.is_some()
    }

    /// Offer completion for the `[[` query at the caret, but not while a composition is open.
    pub(crate) fn update_links(&mut self) {
        let query = self.editor.link_query().filter(|_| self.marked.is_none());
        if query.as_ref().map(|r| r.start) != self.links.dismissed {
            self.links.dismissed = None;
        }
        self.links.completion = query
            .filter(|r| Some(r.start) != self.links.dismissed)
            .map(|r| {
                let choices = matches(&self.links.notes, &self.text()[r.start + 2..r.end]);
                let selected = self
                    .links
                    .completion
                    .as_ref()
                    .filter(|c| c.start == r.start)
                    .map_or(0, |c| c.selected.min(choices.len().saturating_sub(1)));
                Completion {
                    start: r.start,
                    choices,
                    selected,
                }
            });
    }

    /// The completion list and where it shows, if it shows: keys go to it only then.
    fn shown_completion(&self) -> Option<(&Completion, Point<Pixels>)> {
        let c = self.links.completion.as_ref()?;
        if self.picker.is_some() || self.menu.is_some() || self.links.field.is_some() {
            return None;
        }
        Some((c, self.link_anchor(c.start)?))
    }

    pub(crate) fn completion_move(&mut self, down: bool, cx: &mut Context<Self>) -> bool {
        if self.shown_completion().is_none() {
            return false;
        }
        let Some(c) = self
            .links
            .completion
            .as_mut()
            .filter(|c| !c.choices.is_empty())
        else {
            return false;
        };
        let len = c.choices.len();
        c.selected = (c.selected + if down { 1 } else { len - 1 }) % len;
        cx.notify();
        true
    }

    /// Replace the `[[` query at the caret, as it is now, with a link to the chosen note.
    pub(crate) fn completion_accept(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((c, _)) = self.shown_completion() else {
            return false;
        };
        let Some(&i) = c.choices.get(c.selected) else {
            return false;
        };
        let Some(range) = self.editor.link_query().filter(|r| r.start == c.start) else {
            return false;
        };
        let note = self.links.notes[i].clone();
        self.edit(cx, |e| e.insert_link(range, &note.target, &note.title));
        true
    }

    pub(crate) fn follow_link_at(&self, p: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(hit) = self.layout.text_char_at(self.to_page(p), false) else {
            return false;
        };
        let Some(link) = self
            .editor
            .link_at(hit.start)
            .filter(|l| l.range.contains(&hit.start))
        else {
            return false;
        };
        cx.emit(PageEvent::Open(link.target));
        true
    }

    fn open_link(&self, cx: &mut Context<Self>) {
        if let Some(link) = self.editor.link_at(self.editor.sel.head) {
            cx.emit(PageEvent::Open(link.target));
        }
    }

    fn edit_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = match self.editor.link_edit() {
            Some(LinkEdit::Retarget(link)) => link.target,
            Some(LinkEdit::Wrap(_)) => String::new(),
            None => return,
        };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(target));
        let events = cx.subscribe_in(&input, window, |page, input, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                let target = input.read(cx).value().to_string();
                page.dismiss_link_field(window, cx);
                page.edit(cx, |e| e.set_link(&target));
            }
        });
        let focus = input.clone();
        window.defer(cx, move |window, cx| {
            focus.update(cx, |i, cx| i.focus(window, cx))
        });
        self.links.field = Some(Field {
            input,
            _events: events,
        });
        cx.notify();
    }

    pub(crate) fn dismiss_link_field(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.links.field.take().is_none() {
            return false;
        }
        window.focus(&self.focus, cx);
        cx.notify();
        true
    }

    fn cancel_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.dismiss_link_field(window, cx)
            && let Some(c) = self.links.completion.take()
        {
            self.links.dismissed = Some(c.start);
            cx.notify();
        }
    }

    pub(crate) fn link_actions(el: gpui::Div, cx: &mut Context<Self>) -> gpui::Div {
        el.on_action(cx.listener(|v, _: &Cancel, w, cx| v.cancel_link(w, cx)))
            .on_action(cx.listener(|v, _: &OpenLink, _, cx| v.open_link(cx)))
            .on_action(cx.listener(|v, _: &EditLink, w, cx| v.edit_link(w, cx)))
            .on_action(cx.listener(|v, _: &RemoveLink, _, cx| v.edit(cx, |e| e.remove_link())))
    }

    pub(crate) fn link_overlay(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if let Some(field) = &self.links.field {
            let at = self.field_anchor();
            let field = card()
                .key_context("LinkEdit")
                .on_action(cx.listener(|v, _: &Cancel, w, cx| v.cancel_link(w, cx)))
                .on_action(|_: &Enter, _, _| {})
                .on_action(|_: &LineBreak, _, _| {})
                .on_action(|_: &Indent, _, _| {})
                .on_action(|_: &Outdent, _, _| {})
                .on_action(|_: &Up, _, _| {})
                .on_action(|_: &Down, _, _| {})
                .w(px(360.))
                .p_2()
                .child(Input::new(&field.input));
            return Some(overlay(at, field, "link-field"));
        }
        if !self.focus.is_focused(window) || self.picker.is_some() || self.menu.is_some() {
            return None;
        }
        if self.links.completion.is_some() {
            let (c, at) = self.shown_completion()?;
            return Some(overlay(at, self.completion_list(c, cx), "completion"));
        }
        if !self.editor.sel.is_empty()
            || self
                .mouse_selection
                .as_ref()
                .is_some_and(|m| m.last.is_some())
        {
            return None;
        }
        let link = self.editor.link_at(self.editor.sel.head)?;
        let at = self.link_anchor(link.label.as_ref().map_or(link.range.start, |r| r.start))?;
        let m = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        let bar = card()
            .flex()
            .items_center()
            .gap_1()
            .p_1()
            .max_w(px(460.))
            .child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .text_color(style::muted())
                    .child(link.target),
            )
            .child(
                Button::new("link-open", "", style::palette())
                    .icon(ui_kit::Icon::ExternalLink)
                    .label("Open link")
                    .about(format!("Open link ({m}+Enter)"))
                    .on_click(cx.listener(|v, _, _, cx| v.open_link(cx))),
            )
            .child(
                Button::new("link-edit", "", style::palette())
                    .icon(ui_kit::Icon::Pencil)
                    .label("Edit link")
                    .about(format!("Edit link ({m}+K)"))
                    .on_click(cx.listener(|v, _, w, cx| v.edit_link(w, cx))),
            )
            .when(!link.plain, |d| {
                d.child(
                    Button::new("link-remove", "", style::palette())
                        .icon(ui_kit::Icon::Unlink)
                        .label("Remove link")
                        .about(format!("Remove link ({m}+Shift+K)"))
                        .on_click(cx.listener(|v, _, _, cx| v.edit(cx, |e| e.remove_link()))),
                )
            });
        Some(overlay(at, bar, "link-bar"))
    }

    /// Under the selection's start, kept inside the page so the field shows while it has the keys.
    fn field_anchor(&self) -> Point<Pixels> {
        let at = self.editor.sel.range().start;
        let (p, h) = self.layout.caret(at).unwrap_or_default();
        let anchor = self.to_window(p + point(px(0.), h));
        let y = anchor.y.clamp(
            self.bounds.top(),
            self.bounds.bottom().max(self.bounds.top()),
        );
        point(anchor.x, y)
    }

    /// Under offset `at`, while that is in view.
    fn link_anchor(&self, at: usize) -> Option<Point<Pixels>> {
        let (p, h) = self.layout.caret(at)?;
        let anchor = self.to_window(p + point(px(0.), h));
        (anchor.y >= self.bounds.top() && anchor.y <= self.bounds.bottom()).then_some(anchor)
    }

    fn completion_list(&self, c: &Completion, cx: &mut Context<Self>) -> gpui::Div {
        let rows = c.choices.iter().enumerate().map(|(n, &i)| {
            let note = &self.links.notes[i];
            Button::new(format!("note-{i}"), note.title.clone(), style::palette())
                .role(gpui::Role::ListBoxOption)
                .focusable(false)
                .detail(note.detail.clone())
                .pointed(n == c.selected)
                .on_click(cx.listener(move |v, _, _, cx| {
                    if let Some(c) = v.links.completion.as_mut() {
                        c.selected = n;
                    }
                    v.completion_accept(cx);
                }))
        });
        card()
            .w(px(420.))
            .p_1()
            .flex()
            .flex_col()
            .children(rows)
            .when(c.choices.is_empty(), |d| {
                d.child(div().px_3().py_1p5().text_color(style::muted()).child("—"))
            })
    }
}

fn overlay(at: Point<Pixels>, content: gpui::Div, probe: &'static str) -> AnyElement {
    deferred(
        anchored()
            .position(at)
            .snap_to_window_with_margin(px(8.))
            .child(content.child(ui_kit::probe(probe)).occlude()),
    )
    .into_any_element()
}
