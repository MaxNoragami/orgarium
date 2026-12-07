//! Complete and follow links in the source page, edit link targets in place, and draw the overlays over a link: the completion list and the link bar.
use super::notes::matches;
use super::view::TextPage;
use crate::style::card;
use crate::{Cancel, CopyLink, EditLink, NoteRef, OpenLink, PageEvent, RemoveLink, style};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Pixels, Point, Styled,
    Window, anchored, deferred, div, point, prelude::FluentBuilder, px,
};
use org_text::{Link, LinkEdit, LinkQueryKind, Selection};
use ui_kit::{Button, Probed};

#[derive(Default)]
pub(crate) struct Links {
    pub(crate) notes: Vec<NoteRef>,
    pub(crate) completion: Option<Completion>,
    pub(crate) dismissed: Option<usize>,
    /// The title of the note a target leads to, as following it finds it.
    pub(crate) names: Option<Names>,
    /// Cached `(target, destination)` for the active link bar so draw frames do not re-query `names`.
    pub(crate) bar_name: Option<(String, String)>,
    pub(crate) hover: super::link_bar::HoverBar,
}

/// What names the note a link target leads to.
pub type Names = std::rc::Rc<dyn Fn(&str) -> Option<String>>;

pub(crate) struct Completion {
    start: usize,
    choices: Vec<usize>,
    selected: usize,
}

impl TextPage {
    /// The notes `[[` and in-link completion offers, leaving out those whose target a link cannot hold.
    pub fn set_notes(&mut self, mut notes: Vec<NoteRef>, cx: &mut Context<Self>) {
        notes.retain(|n| org_text::valid_target(&n.target));
        self.links.notes = notes;
        self.update_links();
        cx.notify();
    }

    /// How the link bar names the note a target leads to: by the same lookup that following the link uses.
    pub fn set_link_names(
        &mut self,
        names: impl Fn(&str) -> Option<String> + 'static,
        cx: &mut Context<Self>,
    ) {
        self.links.names = Some(std::rc::Rc::new(names));
        self.links.bar_name = None;
        self.sync_bar_name();
        cx.notify();
    }

    /// Whether a menu, the date picker, or the edit menu is open: something that holds a choice outside the text.
    pub fn has_overlay(&self) -> bool {
        self.menu.is_some() || self.picker.is_some() || self.context.is_some()
    }

    /// Close every overlay as Escape would, dropping anything half-typed in one.
    pub fn dismiss_overlays(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.is_some() {
            self.close_menu(window, cx);
        }
        if self.picker.is_some() {
            self.dismiss_picker(window, cx);
        }
        if self.context.is_some() {
            self.close_context(window, cx);
        }
    }

    /// Whether link completion is offered (for tests and tools).
    pub fn is_completing(&self) -> bool {
        self.links.completion.is_some()
    }

    /// Offer completion for the `[[` or in-link target query at the caret, but not while a composition is open.
    pub(crate) fn update_links(&mut self) {
        let query = self.editor.link_query().filter(|_| self.marked.is_none());
        if query.as_ref().map(|q| q.start) != self.links.dismissed {
            self.links.dismissed = None;
        }
        self.links.completion = query
            .filter(|q| Some(q.start) != self.links.dismissed)
            .and_then(|q| {
                let choices = matches(&self.links.notes, &self.text()[q.query.clone()]);
                if choices.is_empty() && matches!(q.kind, LinkQueryKind::Target { .. }) {
                    return None;
                }
                let selected = self
                    .links
                    .completion
                    .as_ref()
                    .filter(|c| c.start == q.start)
                    .map_or(0, |c| c.selected.min(choices.len().saturating_sub(1)));
                Some(Completion {
                    start: q.start,
                    choices,
                    selected,
                })
            });
        self.sync_bar_name();
    }

    /// Focus the page, reveal `link`, and select its target range in place.
    pub(crate) fn select_link_target(
        &mut self,
        link: &Link,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_hover_bar();
        self.links.dismissed = None;
        window.focus(&self.focus, cx);
        let target = link.target_range();
        self.select(
            Selection {
                anchor: target.start,
                head: target.end,
            },
            cx,
        );
    }

    /// Ctrl+K: select an existing link's target in place, or wrap the selection as `[[][label]]` (or `[[]]`) with the caret inside the target brackets.
    pub(crate) fn edit_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_overlay() {
            return;
        }
        if self.editor.in_empty_link() {
            self.links.dismissed = None;
            window.focus(&self.focus, cx);
            self.update_links();
            cx.notify();
            return;
        }
        let Some(edit) = self.editor.link_edit() else {
            return;
        };
        match edit {
            LinkEdit::Retarget(link) => self.select_link_target(&link, window, cx),
            LinkEdit::Wrap(_) => {
                self.links.dismissed = None;
                window.focus(&self.focus, cx);
                self.edit_at_caret(cx, |e| _ = e.edit_link_in_place());
            }
        }
    }

    /// The completion list and where it shows, if it shows: keys go to it only then.
    fn shown_completion(&self) -> Option<(&Completion, Point<Pixels>)> {
        let c = self.links.completion.as_ref()?;
        if self.has_overlay() {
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

    /// Complete the `[[` or in-link target query at the caret with the chosen note.
    pub(crate) fn completion_accept(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((c, _)) = self.shown_completion() else {
            return false;
        };
        let Some(&i) = c.choices.get(c.selected) else {
            return false;
        };
        let Some(query) = self.editor.link_query().filter(|q| q.start == c.start) else {
            return false;
        };
        let note = self.links.notes[i].clone();
        self.edit_at_caret(cx, |e| e.complete_link(&query, &note.target, &note.title));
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

    pub(crate) fn open_link(&self, cx: &mut Context<Self>) {
        if self.has_overlay() {
            return;
        }
        if let Some(link) = self.editor.link_at(self.editor.sel.head) {
            cx.emit(PageEvent::Open(link.target));
        }
    }

    /// Escape on link completion: the text stays as typed.
    pub(crate) fn dismiss_completion(&mut self, cx: &mut Context<Self>) {
        if let Some(c) = self.links.completion.take() {
            self.links.dismissed = Some(c.start);
            self.sync_bar_name();
            cx.notify();
        }
    }

    pub(crate) fn link_actions(el: gpui::Div, cx: &mut Context<Self>) -> gpui::Div {
        el.on_action(cx.listener(|v, _: &Cancel, _, cx| v.dismiss_completion(cx)))
            .on_action(cx.listener(|v, _: &OpenLink, _, cx| v.open_link(cx)))
            .on_action(cx.listener(|v, _: &EditLink, w, cx| v.edit_link(w, cx)))
            .on_action(cx.listener(|v, _: &CopyLink, _, cx| v.copy_link(cx)))
            .on_action(
                cx.listener(|v, _: &RemoveLink, _, cx| v.edit_at_caret(cx, |e| e.remove_link())),
            )
    }

    pub(crate) fn link_overlay(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let focused = self.focus.is_focused(window);
        if self.has_overlay() {
            self.links.hover.bar_bounds.set(None);
            return None;
        }
        if focused && self.links.completion.is_some() {
            self.links.hover.bar_bounds.set(None);
            let (c, at) = self.shown_completion()?;
            return Some(overlay(at, self.completion_list(c, cx), "completion"));
        }
        if let Some(bar) = self.link_bar(focused, cx) {
            return Some(bar);
        }
        self.links.hover.bar_bounds.set(None);
        None
    }

    /// Under offset `at`, while that is in view.
    pub(crate) fn link_anchor(&self, at: usize) -> Option<Point<Pixels>> {
        let (p, h) = self.layout.caret(at)?;
        self.in_view(p + point(px(0.), h))
    }

    /// Page point `p` in the window, while it is in view.
    pub(crate) fn in_view(&self, p: Point<Pixels>) -> Option<Point<Pixels>> {
        let anchor = self.to_window(p);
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
            .surfaced()
            .children(rows)
            .when(c.choices.is_empty(), |d| {
                d.child(div().px_3().py_1p5().text_color(style::muted()).child("—"))
            })
    }
}

pub(crate) fn overlay(at: Point<Pixels>, content: gpui::Div, probe: &'static str) -> AnyElement {
    overlay_at(at, gpui::Anchor::TopLeft, content, probe)
}

/// `content` drawn over the page with its `corner` at `at`.
fn overlay_at(
    at: Point<Pixels>,
    corner: gpui::Anchor,
    content: gpui::Div,
    probe: &'static str,
) -> AnyElement {
    deferred(
        anchored()
            .anchor(corner)
            .position(at)
            .snap_to_window_with_margin(px(8.))
            .child(content.probe(probe).block_mouse_except_scroll()),
    )
    .into_any_element()
}
