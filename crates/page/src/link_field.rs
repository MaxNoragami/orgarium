//! The link field: Ctrl+K types a link's target, or finds a note by its title.
use super::notes::matches;
use super::view::TextPage;
use crate::style::card;
use crate::{Cancel, Down, Enter, Indent, LineBreak, Outdent, Up, style};
use gpui::{
    AppContext, Context, Entity, InteractiveElement, ParentElement, Pixels, Point, Styled,
    Subscription, Window, point, px,
};
use gpui_base::input::{Input, InputEvent, InputState};
use org_text::LinkEdit;
use ui_kit::Button;

pub(crate) struct Field {
    input: Entity<InputState>,
    _events: Subscription,
    /// The notes whose titles match what is typed, and the one Enter takes.
    choices: Vec<usize>,
    selected: usize,
}

/// Whether the field's text reads as a note's title to find, not a target: it has no `:`, as `id:`, `file:`, and web addresses do.
fn is_query(text: &str) -> bool {
    !text.trim().is_empty() && !text.contains(':')
}

impl TextPage {
    /// Open the field on the link at the caret, or on the selection to make it a link.
    pub(crate) fn edit_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = match self.editor.link_edit() {
            Some(LinkEdit::Retarget(link)) => link.target,
            Some(LinkEdit::Wrap(_)) => String::new(),
            None => return,
        };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(target));
        let events = cx.subscribe_in(
            &input,
            window,
            |page, input, event, window, cx| match event {
                InputEvent::PressEnter { .. } => {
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
            choices: Vec::new(),
            selected: 0,
        });
        cx.notify();
    }

    /// The notes whose titles match `typed`, while it reads as a title.
    fn field_search(&mut self, typed: &str, cx: &mut Context<Self>) {
        let choices = if is_query(typed) {
            matches(&self.links.notes, typed.trim())
        } else {
            Vec::new()
        };
        if let Some(f) = self.links.field.as_mut() {
            f.selected = 0;
            f.choices = choices;
            cx.notify();
        }
    }

    /// Enter or Tab: the chosen note's target while notes are offered, else the text as typed.
    fn field_accept(&mut self, typed: String, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = (self.links.field.as_ref())
            .and_then(|f| f.choices.get(f.selected))
            .map(|&i| self.links.notes[i].target.clone());
        if chosen.is_none() && is_query(&typed) {
            return;
        }
        let target = chosen.unwrap_or(typed);
        self.dismiss_link_field(window, cx);
        self.edit(cx, |e| e.set_link(&target));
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
        let rows = field.choices.iter().enumerate().map(|(n, &i)| {
            let note = &self.links.notes[i];
            Button::new(format!("target-{i}"), note.title.clone(), style::palette())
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
            .child(Input::new(&field.input))
            .children(rows)
    }

    /// Under the selection's start, kept inside the page so the field shows while it has the keys.
    pub(crate) fn field_anchor(&self) -> Point<Pixels> {
        let at = self.editor.sel.range().start;
        let (p, h) = self.layout.caret(at).unwrap_or_default();
        let anchor = self.to_window(p + point(px(0.), h));
        let y = anchor.y.clamp(
            self.bounds.top(),
            self.bounds.bottom().max(self.bounds.top()),
        );
        point(anchor.x, y)
    }
}
