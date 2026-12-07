//! The link field: Ctrl+K types a link's target, or finds a note by its title.
use super::notes::matches;
use super::view::TextPage;
use crate::NoteRef;
use crate::style::card;
use crate::{Cancel, Down, Enter, Indent, LineBreak, Outdent, Up, style};
use gpui::{
    AppContext, Context, Entity, InteractiveElement, ParentElement, Pixels, Point, Styled,
    Subscription, Window, point, px,
};
use gpui_base::input::{Input, InputEvent, InputState};
use org_text::{LinkDraft, LinkEdit};
use ui_kit::{Button, Probed};

pub(crate) struct Field {
    input: Entity<InputState>,
    _events: Subscription,
    /// What the field changes, with the text it covered when it opened.
    draft: LinkDraft,
    /// The notes whose titles match what is typed, as the notes were when it was typed, and the one Enter takes.
    choices: Vec<NoteRef>,
    selected: usize,
}

/// Whether the field's text reads as a note's title to find, not a target: it has no `:`, as `id:`, `file:`, and web addresses do.
fn is_query(text: &str) -> bool {
    !text.trim().is_empty() && !text.contains(':')
}

impl TextPage {
    /// Open the field on the link at the caret, or on the selection to make it a link.
    pub(crate) fn edit_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_overlay() {
            return;
        }
        let Some(draft) = self.editor.link_draft() else {
            return;
        };
        self.edit_link_draft(draft, window, cx);
    }

    /// Open the link field for `draft`.
    pub(crate) fn edit_link_draft(
        &mut self,
        draft: LinkDraft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.has_overlay() {
            return;
        }
        self.clear_hover_bar();
        let target = match &draft.edit {
            LinkEdit::Retarget(link) => link.target.clone(),
            LinkEdit::Wrap(_) => String::new(),
        };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(target));
        let events = cx.subscribe_in(
            &input,
            window,
            |page, input, event, window, cx| match event {
                InputEvent::PressEnter {
                    secondary: false, ..
                } => {
                    let typed = input.read(cx).value().to_string();
                    page.field_accept(typed, window, cx);
                }
                InputEvent::Change => {
                    let typed = input.read(cx).value().to_string();
                    page.field_search(&typed, cx);
                }
                _ => {}
            },
        );
        let focus = input.clone();
        window.defer(cx, move |window, cx| {
            focus.update(cx, |i, cx| {
                i.select_all(window, cx);
                i.focus(window, cx);
            })
        });
        self.links.field = Some(Field {
            input,
            _events: events,
            draft,
            choices: Vec::new(),
            selected: 0,
        });
        self.sync_overlay(cx);
        cx.notify();
    }

    /// Offer the notes again from the list as it is now, after it changed under the field.
    pub(crate) fn field_notes_changed(&mut self, cx: &mut Context<Self>) {
        let typed = (self.links.field.as_ref()).map(|f| f.input.read(cx).value().to_string());
        if let Some(typed) = typed {
            self.field_search(&typed, cx);
        }
    }

    /// The notes whose titles match `typed`, while it reads as a title.
    fn field_search(&mut self, typed: &str, cx: &mut Context<Self>) {
        let notes = &self.links.notes;
        let choices = match is_query(typed) {
            true => (matches(notes, typed.trim()).into_iter())
                .map(|i| notes[i].clone())
                .collect(),
            false => Vec::new(),
        };
        if let Some(f) = self.links.field.as_mut() {
            f.selected = 0;
            f.choices = choices;
            cx.notify();
        }
    }

    /// Enter or Tab: the chosen note's target, labelled with its title where a label is needed, while notes are offered; else the text as typed. It writes where the field opened, and nothing when the text there changed.
    fn field_accept(&mut self, typed: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.links.field.as_ref() else {
            return;
        };
        let chosen = field.choices.get(field.selected).cloned();
        if chosen.is_none() && is_query(&typed) {
            return;
        }
        let draft = field.draft.clone();
        self.dismiss_link_field(window, cx);
        let (target, title) = match &chosen {
            Some(note) => (note.target.clone(), Some(note.title.to_string())),
            None => (typed, None),
        };
        self.edit(cx, |e| _ = e.apply_link(&draft, &target, title.as_deref()));
    }

    fn field_move(&mut self, down: bool, cx: &mut Context<Self>) {
        if let Some(f) = self.links.field.as_mut().filter(|f| !f.choices.is_empty()) {
            let len = f.choices.len();
            f.selected = (f.selected + if down { 1 } else { len - 1 }) % len;
            cx.notify();
        }
    }

    pub(crate) fn dismiss_link_field(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.links.field.take().is_none() {
            return false;
        }
        self.sync_overlay(cx);
        window.focus(&self.focus, cx);
        cx.notify();
        true
    }

    pub(crate) fn cancel_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.dismiss_link_field(window, cx) {
            self.dismiss_completion(cx);
        }
    }

    pub(crate) fn field_view(&self, field: &Field, cx: &mut Context<Self>) -> gpui::Div {
        let typed = |v: &TextPage, cx: &Context<TextPage>| {
            (v.links.field.as_ref()).map(|f| f.input.read(cx).value().to_string())
        };
        let rows = field.choices.iter().enumerate().map(|(n, note)| {
            Button::new(format!("target-{n}"), note.title.clone(), style::palette())
                .role(gpui::Role::ListBoxOption)
                .focusable(false)
                .detail(note.detail.clone())
                .pointed(n == field.selected)
                .on_click(cx.listener(move |v, _, w, cx| {
                    if let Some(f) = v.links.field.as_mut() {
                        f.selected = n;
                    }
                    let text = typed(v, cx).unwrap_or_default();
                    v.field_accept(text, w, cx);
                }))
        });
        card()
            .key_context("LinkEdit")
            .on_action(cx.listener(|v, _: &Cancel, w, cx| v.cancel_link(w, cx)))
            .on_action(|_: &Enter, _, _| {})
            .on_action(|_: &LineBreak, _, _| {})
            .on_action(cx.listener(move |v, _: &Indent, w, cx| {
                if let Some(text) = typed(v, cx) {
                    v.field_accept(text, w, cx);
                }
            }))
            .on_action(|_: &Outdent, _, _| {})
            .on_action(cx.listener(|v, _: &Up, _, cx| v.field_move(false, cx)))
            .on_action(cx.listener(|v, _: &Down, _, cx| v.field_move(true, cx)))
            .w(px(420.))
            .p_2()
            .flex()
            .flex_col()
            .gap_1()
            .surfaced()
            .child(Input::new(&field.input))
            .children(rows)
    }

    /// Under the draft's start (or the selection's), kept inside the page so the field shows while it has the keys.
    pub(crate) fn field_anchor(&self) -> Point<Pixels> {
        let at = self.links.field.as_ref().map_or_else(
            || self.editor.sel.range().start,
            |f| match &f.draft.edit {
                LinkEdit::Retarget(link) => link.range.start,
                LinkEdit::Wrap(sel) => sel.start,
            },
        );
        let (p, h) = self.layout.caret(at).unwrap_or_default();
        let anchor = self.to_window(p + point(px(0.), h));
        let y = anchor.y.clamp(
            self.bounds.top(),
            self.bounds.bottom().max(self.bounds.top()),
        );
        point(anchor.x, y)
    }
}
