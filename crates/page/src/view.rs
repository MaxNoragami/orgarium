//! Page state and commands.
use crate::layout::{Bias, PageLayout};
use crate::*;
use folio_doc::{Document, MarkKind};
use folio_edit::{Dir, Editor, Pos, Selection, Unit};
use gpui::{
    Bounds, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable, IntoElement, Pixels,
    Point, Render, Window, div, point, prelude::*, px,
};
use std::ops::Range;

pub enum PageEvent {
    /// The document changed; carries the editor version.
    Changed(u64),
    /// Follow a link target.
    Open(String),
}

pub struct PageView {
    pub editor: Editor,
    pub(crate) focus: FocusHandle,
    pub(crate) layout: PageLayout,
    /// Viewport bounds in window coordinates.
    pub(crate) bounds: Bounds<Pixels>,
    /// Left edge of the text column within the viewport.
    pub(crate) column: Pixels,
    pub(crate) scroll: Pixels,
    pub(crate) autoscroll: bool,
    pub(crate) dragging: bool,
    goal_x: Option<Pixels>,
    /// IME composition: block and model range.
    pub(crate) marked: Option<(usize, Range<usize>)>,
    pub(crate) notes: Vec<crate::NoteRef>,
    pub(crate) completion: Option<crate::links::Completion>,
    /// Completion closed with Escape at this `[[`.
    pub(crate) dismissed: Option<(usize, usize)>,
    pub(crate) link_edit: Option<crate::links::LinkEdit>,
}

impl EventEmitter<PageEvent> for PageView {}

impl Focusable for PageView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

pub const COLUMN: f32 = 700.;

impl PageView {
    pub fn new(doc: Document, cx: &mut Context<Self>) -> Self {
        Self {
            editor: Editor::new(doc),
            focus: cx.focus_handle(),
            layout: PageLayout::default(),
            bounds: Bounds::default(),
            column: px(0.),
            scroll: px(0.),
            autoscroll: true,
            dragging: false,
            goal_x: None,
            marked: None,
            notes: Vec::new(),
            completion: None,
            dismissed: None,
            link_edit: None,
        }
    }

    /// The last layout (for tests and tools).
    pub fn layout(&self) -> &PageLayout {
        &self.layout
    }

    /// Text of block `i` as laid out on screen (for tests and tools).
    pub fn shown_text(&self, i: usize) -> String {
        self.layout
            .block(i)
            .map_or_else(String::new, |b| b.display.text.clone())
    }

    /// Is the link target field open?
    pub fn is_editing_link(&self) -> bool {
        self.link_edit.is_some()
    }

    /// Titles currently offered by `[[` completion.
    pub fn completion_titles(&self) -> Vec<String> {
        self.completion.as_ref().map_or_else(Vec::new, |c| {
            c.items
                .iter()
                .map(|&i| self.notes[i].title.to_string())
                .collect()
        })
    }

    /// Put the caret at `pos` and scroll it into view.
    pub fn set_caret(&mut self, pos: Pos, cx: &mut Context<Self>) {
        self.editor.set_selection(Selection::caret(pos));
        self.autoscroll = true;
        cx.notify();
    }

    /// Window point at the middle of the caret for `pos`, if laid out.
    pub fn point_of(&self, pos: Pos) -> Option<Point<Pixels>> {
        let (p, h) = self.layout.caret(pos)?;
        Some(self.to_window(p + point(px(0.), h / 2.)))
    }

    /// Window point to page content point.
    pub(crate) fn to_page(&self, p: Point<Pixels>) -> Point<Pixels> {
        point(
            p.x - self.bounds.left() - self.column,
            p.y - self.bounds.top() + self.scroll,
        )
    }

    /// Page content point to window point.
    pub(crate) fn to_window(&self, p: Point<Pixels>) -> Point<Pixels> {
        point(
            p.x + self.bounds.left() + self.column,
            p.y + self.bounds.top() - self.scroll,
        )
    }

    /// Call after any command: keeps the caret visible and reports edits.
    pub(crate) fn changed(&mut self, before: u64, keep_goal: bool, cx: &mut Context<Self>) {
        if !keep_goal {
            self.goal_x = None;
        }
        self.autoscroll = true;
        if self.editor.version != before {
            self.marked = None;
            cx.emit(PageEvent::Changed(self.editor.version));
        }
        self.update_completion();
        cx.notify();
    }

    fn edit(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Editor)) {
        let before = self.editor.version;
        f(&mut self.editor);
        self.changed(before, false, cx);
    }

    fn horizontal(&mut self, dir: Dir, unit: Unit, extend: bool, cx: &mut Context<Self>) {
        self.edit(cx, |e| e.move_caret(dir, unit, extend));
    }

    fn vertical(&mut self, down: bool, extend: bool, cx: &mut Context<Self>) {
        if !extend && self.completion_move(down, cx) {
            return;
        }
        let head = self.editor.sel.head;
        let goal = self
            .goal_x
            .unwrap_or_else(|| self.layout.caret(head).map_or(px(0.), |(p, _)| p.x));
        let target = self.layout.vertical(&self.editor, head, goal, down);
        self.select_to(target, extend);
        self.goal_x = Some(goal);
        let v = self.editor.version;
        self.changed(v, true, cx);
    }

    fn row_edge(&mut self, end: bool, extend: bool, cx: &mut Context<Self>) {
        let target = self.layout.row_edge(self.editor.sel.head, end);
        self.select_to(target, extend);
        let v = self.editor.version;
        self.changed(v, false, cx);
    }

    fn page(&mut self, down: bool, cx: &mut Context<Self>) {
        let Some((p, _)) = self.layout.caret(self.editor.sel.head) else {
            return;
        };
        let jump = (self.bounds.size.height - px(60.)).max(px(40.));
        let y = if down { p.y + jump } else { p.y - jump };
        let bias = if down { Bias::After } else { Bias::Before };
        let target = self
            .layout
            .hit(&self.editor, point(p.x, y.max(px(0.))), bias);
        self.scroll = (self.scroll + if down { jump } else { -jump }).max(px(0.));
        self.select_to(target, false);
        let v = self.editor.version;
        self.changed(v, true, cx);
    }

    pub(crate) fn select_to(&mut self, head: Pos, extend: bool) {
        let anchor = if extend { self.editor.sel.anchor } else { head };
        self.editor.set_selection(Selection { anchor, head });
    }

    fn copy(&mut self, cut: bool, cx: &mut Context<Self>) {
        if self.editor.sel.is_empty() {
            return;
        }
        let item = ClipboardItem::new_string_with_metadata(
            self.editor.copy_plain(),
            self.editor.copy_org(),
        );
        cx.write_to_clipboard(item);
        if cut {
            self.edit(cx, |e| e.delete(Dir::Back, Unit::Grapheme));
        }
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        let org = item.metadata().cloned();
        let text = item.text().unwrap_or_default();
        self.edit(cx, |e| match org {
            Some(org) => e.paste_org(&org),
            None => e.paste_plain(&text),
        });
    }

    /// Toggle the checkbox of list item `i`.
    pub(crate) fn toggle_checkbox(&mut self, i: usize, cx: &mut Context<Self>) {
        let before = self.editor.version;
        self.editor.toggle_checkbox(i);
        self.changed(before, false, cx);
    }

    fn heading(&mut self, level: usize, cx: &mut Context<Self>) {
        self.edit(cx, |e| e.set_heading(level));
    }

    fn mark(&mut self, kind: MarkKind, cx: &mut Context<Self>) {
        self.edit(cx, |e| e.toggle_mark(kind));
    }
}

impl Render for PageView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let overlays = self.overlays(window, cx);
        div()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .bg(style::paper())
            .on_action(
                cx.listener(|v, _: &Left, _, cx| {
                    v.horizontal(Dir::Back, Unit::Grapheme, false, cx)
                }),
            )
            .on_action(cx.listener(|v, _: &Right, _, cx| {
                v.horizontal(Dir::Forward, Unit::Grapheme, false, cx)
            }))
            .on_action(cx.listener(|v, _: &SelectLeft, _, cx| {
                v.horizontal(Dir::Back, Unit::Grapheme, true, cx)
            }))
            .on_action(cx.listener(|v, _: &SelectRight, _, cx| {
                v.horizontal(Dir::Forward, Unit::Grapheme, true, cx)
            }))
            .on_action(
                cx.listener(|v, _: &WordLeft, _, cx| {
                    v.horizontal(Dir::Back, Unit::Word, false, cx)
                }),
            )
            .on_action(cx.listener(|v, _: &WordRight, _, cx| {
                v.horizontal(Dir::Forward, Unit::Word, false, cx)
            }))
            .on_action(cx.listener(|v, _: &SelectWordLeft, _, cx| {
                v.horizontal(Dir::Back, Unit::Word, true, cx)
            }))
            .on_action(cx.listener(|v, _: &SelectWordRight, _, cx| {
                v.horizontal(Dir::Forward, Unit::Word, true, cx)
            }))
            .on_action(cx.listener(|v, _: &DocStart, _, cx| {
                v.horizontal(Dir::Back, Unit::Document, false, cx)
            }))
            .on_action(cx.listener(|v, _: &DocEnd, _, cx| {
                v.horizontal(Dir::Forward, Unit::Document, false, cx)
            }))
            .on_action(cx.listener(|v, _: &SelectDocStart, _, cx| {
                v.horizontal(Dir::Back, Unit::Document, true, cx)
            }))
            .on_action(cx.listener(|v, _: &SelectDocEnd, _, cx| {
                v.horizontal(Dir::Forward, Unit::Document, true, cx)
            }))
            .on_action(cx.listener(|v, _: &Up, _, cx| v.vertical(false, false, cx)))
            .on_action(cx.listener(|v, _: &Down, _, cx| v.vertical(true, false, cx)))
            .on_action(cx.listener(|v, _: &SelectUp, _, cx| v.vertical(false, true, cx)))
            .on_action(cx.listener(|v, _: &SelectDown, _, cx| v.vertical(true, true, cx)))
            .on_action(cx.listener(|v, _: &Home, _, cx| v.row_edge(false, false, cx)))
            .on_action(cx.listener(|v, _: &End, _, cx| v.row_edge(true, false, cx)))
            .on_action(cx.listener(|v, _: &SelectHome, _, cx| v.row_edge(false, true, cx)))
            .on_action(cx.listener(|v, _: &SelectEnd, _, cx| v.row_edge(true, true, cx)))
            .on_action(cx.listener(|v, _: &PageUp, _, cx| v.page(false, cx)))
            .on_action(cx.listener(|v, _: &PageDown, _, cx| v.page(true, cx)))
            .on_action(cx.listener(|v, _: &Backspace, _, cx| {
                v.edit(cx, |e| e.delete(Dir::Back, Unit::Grapheme))
            }))
            .on_action(cx.listener(|v, _: &Delete, _, cx| {
                v.edit(cx, |e| e.delete(Dir::Forward, Unit::Grapheme))
            }))
            .on_action(cx.listener(|v, _: &DeleteWordBack, _, cx| {
                v.edit(cx, |e| e.delete(Dir::Back, Unit::Word))
            }))
            .on_action(cx.listener(|v, _: &DeleteWordForward, _, cx| {
                v.edit(cx, |e| e.delete(Dir::Forward, Unit::Word))
            }))
            .on_action(cx.listener(|v, _: &Enter, _, cx| {
                if !v.completion_accept(cx) {
                    v.edit(cx, Editor::enter)
                }
            }))
            .on_action(cx.listener(|v, _: &LineBreak, _, cx| v.edit(cx, Editor::line_break)))
            .on_action(cx.listener(|v, _: &Indent, _, cx| {
                if v.completion_accept(cx) {
                    return;
                }
                v.edit(cx, |e| {
                    e.indent(false);
                })
            }))
            .on_action(cx.listener(|v, _: &Outdent, _, cx| {
                v.edit(cx, |e| {
                    e.indent(true);
                })
            }))
            .on_action(cx.listener(|v, _: &SelectAll, _, cx| v.edit(cx, Editor::select_all)))
            .on_action(cx.listener(|v, _: &Undo, _, cx| {
                v.edit(cx, |e| {
                    e.undo();
                })
            }))
            .on_action(cx.listener(|v, _: &Redo, _, cx| {
                v.edit(cx, |e| {
                    e.redo();
                })
            }))
            .on_action(cx.listener(|v, _: &Bold, _, cx| v.mark(MarkKind::Bold, cx)))
            .on_action(cx.listener(|v, _: &Italic, _, cx| v.mark(MarkKind::Italic, cx)))
            .on_action(cx.listener(|v, _: &Underline, _, cx| v.mark(MarkKind::Underline, cx)))
            .on_action(cx.listener(|v, _: &Code, _, cx| v.mark(MarkKind::Code, cx)))
            .on_action(cx.listener(|v, _: &Strike, _, cx| v.mark(MarkKind::Strike, cx)))
            .on_action(cx.listener(|v, _: &Paragraph, _, cx| v.heading(0, cx)))
            .on_action(cx.listener(|v, _: &Heading1, _, cx| v.heading(1, cx)))
            .on_action(cx.listener(|v, _: &Heading2, _, cx| v.heading(2, cx)))
            .on_action(cx.listener(|v, _: &Heading3, _, cx| v.heading(3, cx)))
            .on_action(cx.listener(|v, _: &Copy, _, cx| v.copy(false, cx)))
            .on_action(cx.listener(|v, _: &Cut, _, cx| v.copy(true, cx)))
            .on_action(cx.listener(|v, _: &Paste, _, cx| v.paste(cx)))
            .on_action(cx.listener(|v, _: &Cancel, window, cx| v.cancel(window, cx)))
            .on_action(cx.listener(|v, _: &EditLink, window, cx| v.edit_link(window, cx)))
            .on_action(cx.listener(|v, _: &RemoveLink, _, cx| v.remove_link(cx)))
            .on_action(cx.listener(|v, _: &OpenLink, _, cx| v.open_link(cx)))
            .child(crate::element::PageElement::new(cx.entity()))
            .children(overlays)
    }
}
