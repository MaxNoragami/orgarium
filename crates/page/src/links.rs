//! Links on the page: `[[` completion, the link popover, editing targets.
use crate::view::PageView;
use crate::{PageEvent, style};
use folio_doc::{ATOM, MarkKind};
use folio_edit::LinkKind;
use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, anchored,
    deferred, div, point, prelude::FluentBuilder, px,
};
use gpui_base::input::{Input, InputEvent, InputState};

/// A note the page can link to.
#[derive(Clone, Debug)]
pub struct NoteRef {
    pub title: SharedString,
    /// Link target to write, e.g. `id:…` or `file:…`.
    pub target: String,
    /// Where the note lives, shown dimmed.
    pub detail: SharedString,
}

pub struct Completion {
    pub block: usize,
    /// Model offset of the typed `[[`.
    pub start: usize,
    pub items: Vec<usize>,
    pub selected: usize,
}

/// What the popover text field edits.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    /// The target of the link at the caret, or a new link on the selection.
    Link,
    /// The tags of the heading at this block.
    Tags(usize),
}

pub struct Field {
    pub kind: FieldKind,
    pub input: Entity<InputState>,
    _events: Subscription,
}

/// Rank of `title` for `query`: prefix, word start, substring, subsequence.
fn rank(title: &str, query: &str) -> Option<u8> {
    if query.is_empty() {
        return Some(0);
    }
    let (t, q) = (title.to_lowercase(), query.to_lowercase());
    if t.starts_with(&q) {
        return Some(0);
    }
    if t.split(|c: char| !c.is_alphanumeric())
        .any(|w| w.starts_with(&q))
    {
        return Some(1);
    }
    if t.contains(&q) {
        return Some(2);
    }
    // Initials: "ks" finds "Kant's Synthesis".
    let initials: String = t
        .split(|c: char| !c.is_alphanumeric())
        .filter_map(|w| w.chars().next())
        .collect();
    let mut chars = initials.chars();
    q.chars().all(|c| chars.any(|x| x == c)).then_some(3)
}

pub fn matches(notes: &[NoteRef], query: &str) -> Vec<usize> {
    let mut found: Vec<(u8, usize)> = notes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| rank(&n.title, query).map(|r| (r, i)))
        .collect();
    found.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| notes[a.1].title.cmp(&notes[b.1].title))
    });
    found.into_iter().take(8).map(|(_, i)| i).collect()
}

struct Tip(SharedString);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded(px(6.))
            .bg(style::ink())
            .text_color(style::paper())
            .font_family(style::SANS)
            .text_size(px(12.))
            .child(self.0.clone())
    }
}

fn card() -> gpui::Div {
    div()
        .bg(style::paper())
        .border_1()
        .border_color(style::faint())
        .rounded(px(8.))
        .shadow_md()
        .font_family(style::SANS)
        .text_size(px(13.))
        .text_color(style::ink())
}

impl PageView {
    pub fn set_notes(&mut self, notes: Vec<NoteRef>, cx: &mut Context<Self>) {
        self.notes = notes;
        self.update_completion();
        cx.notify();
    }

    /// Open, move or close `[[` completion after a change.
    pub(crate) fn update_completion(&mut self) {
        let sel = self.editor.sel;
        let p = sel.head;
        let found = (sel.is_empty() && self.editor.editable(p.block))
            .then(|| {
                let r = self.editor.rich(p.block);
                let before = &r.text[..p.offset];
                let start = before.rfind("[[")?;
                let query = &before[start + 2..];
                let literal = r.marks.iter().any(|m| {
                    m.kind.literal()
                        && m.kind != MarkKind::Url
                        && m.range.start <= start
                        && start < m.range.end
                });
                let open = !literal
                    && query.len() <= 80
                    && !query.contains([']', '\n', ATOM])
                    && self.dismissed != Some((p.block, start));
                open.then(|| (start, query.to_owned()))
            })
            .flatten();
        self.completion = found.map(|(start, query)| {
            let items = matches(&self.notes, &query);
            let selected = self
                .completion
                .as_ref()
                .filter(|c| c.block == p.block && c.start == start)
                .map_or(0, |c| c.selected.min(items.len().saturating_sub(1)));
            Completion {
                block: p.block,
                start,
                items,
                selected,
            }
        });
    }

    /// Up/Down in the completion list; false when it isn't open.
    pub(crate) fn completion_move(&mut self, down: bool, cx: &mut Context<Self>) -> bool {
        let Some(c) = self.completion.as_mut().filter(|c| !c.items.is_empty()) else {
            return false;
        };
        let n = c.items.len();
        c.selected = if down {
            (c.selected + 1) % n
        } else {
            (c.selected + n - 1) % n
        };
        cx.notify();
        true
    }

    /// Enter/Tab in the completion list; false when it isn't open.
    pub(crate) fn completion_accept(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(c) = self.completion.take() else {
            return false;
        };
        let Some(&i) = c.items.get(c.selected) else {
            self.completion = Some(c);
            return false;
        };
        let note = self.notes[i].clone();
        let before = self.editor.version;
        let end = self.editor.sel.head.offset;
        self.editor
            .insert_link(c.start..end, &note.target, &note.title);
        self.changed(before, false, cx);
        true
    }

    /// Escape: close completion or the link editor.
    pub(crate) fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(c) = self.completion.take() {
            self.dismissed = Some((c.block, c.start));
        } else if self.field.take().is_some() || self.picker.take().is_some() {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    pub(crate) fn open_link(&mut self, cx: &mut Context<Self>) {
        if let Some(link) = self.editor.link_at(self.editor.sel.head) {
            cx.emit(PageEvent::Open(link.target));
        }
    }

    pub(crate) fn remove_link(&mut self, cx: &mut Context<Self>) {
        let before = self.editor.version;
        self.editor.remove_link();
        self.changed(before, false, cx);
    }

    /// Ctrl+K: edit the target of the link at the caret, or link the selection.
    pub(crate) fn edit_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self
            .editor
            .link_at(self.editor.sel.head)
            .filter(|_| self.editor.sel.is_empty())
            .map(|l| l.target)
            .unwrap_or_default();
        self.open_field(FieldKind::Link, current, window, cx);
    }

    /// Alt+Q or a click on a tag: edit a heading's tags, space-separated.
    pub(crate) fn edit_tags(&mut self, block: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(h) = self.editor.heading_of(block) else {
            return;
        };
        let tags = self
            .editor
            .heading(h)
            .map(|x| x.tags.join(" "))
            .unwrap_or_default();
        self.open_field(FieldKind::Tags(h), tags, window, cx);
    }

    fn open_field(
        &mut self,
        kind: FieldKind,
        value: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        let events = cx.subscribe_in(&input, window, move |page, input, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                let value = input.read(cx).value().to_string();
                let before = page.editor.version;
                match kind {
                    FieldKind::Link => page.editor.set_link(&value),
                    FieldKind::Tags(h) => {
                        let tags = value.split([' ', ':', ',']).map(str::to_owned).collect();
                        page.editor.set_tags(h, tags);
                    }
                }
                page.field = None;
                window.focus(&page.focus, cx);
                page.changed(before, false, cx);
            }
        });
        let focus = input.clone();
        window.defer(cx, move |window, cx| {
            focus.update(cx, |i, cx| i.focus(window, cx))
        });
        self.field = Some(Field {
            kind,
            input,
            _events: events,
        });
        cx.notify();
    }

    /// Popovers anchored to the text: completion, link actions, link editor.
    pub(crate) fn overlays(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let head = self.editor.sel.head;
        let below = |pos| {
            self.layout
                .caret(pos)
                .map(|(p, h)| self.to_window(p + point(px(-6.), h + px(4.))))
        };
        if let Some(edit) = &self.field {
            let anchor = match edit.kind {
                FieldKind::Link => self.editor.sel.start(),
                FieldKind::Tags(h) => folio_edit::Pos::new(h, 0),
            };
            let at = below(anchor)?;
            let field = card()
                .key_context("FolioLinkEdit")
                .on_action(cx.listener(|v, _: &crate::Cancel, window, cx| v.cancel(window, cx)))
                // The field's keys stop here; they must not edit the page.
                .on_action(|_: &crate::Enter, _, _| {})
                .on_action(|_: &crate::LineBreak, _, _| {})
                .on_action(|_: &crate::Indent, _, _| {})
                .on_action(|_: &crate::Outdent, _, _| {})
                .on_action(|_: &crate::Up, _, _| {})
                .on_action(|_: &crate::Down, _, _| {})
                .w(px(360.))
                .p_2()
                .child(
                    div()
                        .px_2()
                        .py_1()
                        .rounded(px(5.))
                        .border_1()
                        .border_color(style::accent())
                        .child(Input::new(&edit.input)),
                );
            return Some(
                deferred(
                    anchored()
                        .position(at)
                        .snap_to_window_with_margin(px(8.))
                        .child(field.occlude()),
                )
                .into_any_element(),
            );
        }
        if !self.focus.is_focused(window) {
            return None;
        }
        if let Some(c) = &self.completion {
            let at = below(folio_edit::Pos::new(c.block, c.start))?;
            let rows = c.items.iter().enumerate().map(|(n, &i)| {
                let note = &self.notes[i];
                div()
                    .id(("note", i))
                    .px_3()
                    .py_1p5()
                    .flex()
                    .justify_between()
                    .gap_4()
                    .rounded(px(5.))
                    .when(n == c.selected, |d| d.bg(style::chip()))
                    .hover(|d| d.bg(style::chip()))
                    .cursor_pointer()
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if let Some(c) = v.completion.as_mut() {
                            c.selected = n;
                        }
                        v.completion_accept(cx);
                    }))
                    .child(div().child(note.title.clone()))
                    .child(
                        div()
                            .text_color(style::muted())
                            .text_size(px(12.))
                            .child(note.detail.clone()),
                    )
            });
            let list = card()
                .w(px(420.))
                .p_1()
                .children(rows)
                .when(c.items.is_empty(), |d| {
                    d.child(div().px_3().py_1p5().text_color(style::muted()).child("—"))
                });
            return Some(
                deferred(
                    anchored()
                        .position(at)
                        .snap_to_window_with_margin(px(8.))
                        .child(list.occlude()),
                )
                .into_any_element(),
            );
        }
        if !self.editor.sel.is_empty() || self.dragging {
            return None;
        }
        let link = self.editor.link_at(head)?;
        let at = below(folio_edit::Pos::new(link.block, link.range.start))?;
        let shown: SharedString = self
            .notes
            .iter()
            .find(|n| n.target == link.target)
            .map_or_else(|| link.target.clone().into(), |n| n.title.clone());
        let button = |id: &'static str, glyph: &'static str, tip: &'static str| {
            div()
                .id(id)
                .w(px(28.))
                .h(px(26.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(5.))
                .text_color(style::muted())
                .hover(|d| d.bg(style::chip()).text_color(style::ink()))
                .cursor_pointer()
                .tooltip(move |_, cx| cx.new(|_| Tip(tip.into())).into())
                .child(glyph)
        };
        let bar = card()
            .flex()
            .items_center()
            .gap_1()
            .pl_3()
            .pr_1()
            .py_1()
            .max_w(px(460.))
            .child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .text_color(style::muted())
                    .child(shown),
            )
            .child(
                button("link-open", "↗", "Open link  Ctrl+Enter")
                    .on_click(cx.listener(|v, _, _, cx| v.open_link(cx))),
            )
            .child(
                button("link-edit", "✎", "Edit link  Ctrl+K")
                    .on_click(cx.listener(|v, _, window, cx| v.edit_link(window, cx))),
            )
            .when(link.kind != LinkKind::Url, |d| {
                d.child(
                    button("link-remove", "⊘", "Remove link  Ctrl+Shift+K")
                        .on_click(cx.listener(|v, _, _, cx| v.remove_link(cx))),
                )
            });
        Some(
            deferred(
                anchored()
                    .position(at)
                    .snap_to_window_with_margin(px(8.))
                    .child(bar.occlude()),
            )
            .into_any_element(),
        )
    }
}
