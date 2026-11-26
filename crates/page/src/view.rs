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
    pub(crate) field: Option<crate::links::Field>,
    /// Scroll this position into view on the next frame.
    pub(crate) scroll_target: Option<Pos>,
    pub(crate) picker: Option<crate::picker::Picker>,
    /// The state or priority menu of a heading.
    pub(crate) menu: Option<crate::menu::Menu>,
    /// Blocks whose fold (drawer, settings) is open.
    pub(crate) expanded: std::collections::HashSet<usize>,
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
            field: None,
            scroll_target: None,
            picker: None,
            menu: None,
            expanded: Default::default(),
        }
    }

    /// The last layout (for tests and tools).
    pub fn layout(&self) -> &PageLayout {
        &self.layout
    }

    /// Window point at the centre of chip `n` of block `i` (for tests and tools).
    pub fn chip_point(&self, i: usize, n: usize) -> Option<Point<Pixels>> {
        let b = self.layout.block(i)?;
        let c = b.chips.get(n)?;
        Some(self.to_window(c.bounds.center() + point(px(0.), b.top)))
    }

    /// Kinds of the chips on block `i`: todo, priority, tags, planning,
    /// fold, label (for tests and playbooks).
    pub fn chip_kinds(&self, i: usize) -> Vec<String> {
        use crate::chips::ChipKind;
        let Some(b) = self.layout.block(i) else {
            return Vec::new();
        };
        b.chips
            .iter()
            .map(|c| match c.kind {
                ChipKind::Todo => "todo",
                ChipKind::Priority => "priority",
                ChipKind::Tags(_) => "tags",
                ChipKind::Planning(_) => "planning",
                ChipKind::Fold => "fold",
                ChipKind::Label => "label",
            })
            .map(String::from)
            .collect()
    }

    /// The open popover: picker, field, completion or none.
    pub fn popover(&self) -> &'static str {
        if self.picker.is_some() {
            "picker"
        } else if self.menu.is_some() {
            "menu"
        } else if self.field.is_some() {
            "field"
        } else if self
            .completion
            .as_ref()
            .is_some_and(|c| !c.items.is_empty())
        {
            "completion"
        } else {
            "none"
        }
    }

    /// Scroll so `pos` is visible, as a person would before clicking it.
    pub fn reveal(&mut self, pos: Pos, cx: &mut Context<Self>) {
        self.scroll_target = Some(pos);
        cx.notify();
    }

    /// Is `pos` inside the visible part of the page?
    pub fn is_visible(&self, pos: Pos) -> bool {
        self.layout.caret(pos).is_some_and(|(p, h)| {
            p.y >= self.scroll && p.y + h <= self.scroll + self.bounds.size.height
        })
    }

    /// Is the date picker open?
    pub fn is_picking_date(&self) -> bool {
        self.picker.is_some()
    }

    /// Text of block `i` as laid out on screen (for tests and tools).
    pub fn shown_text(&self, i: usize) -> String {
        self.layout
            .block(i)
            .map_or_else(String::new, |b| b.display.text.clone())
    }

    /// Is the link target field open?
    pub fn is_editing_link(&self) -> bool {
        self.field
            .as_ref()
            .is_some_and(|f| f.kind == crate::links::FieldKind::Link)
    }

    /// Act on a click on a chip in block `block`.
    pub(crate) fn chip_clicked(
        &mut self,
        block: usize,
        kind: crate::chips::ChipKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::chips::ChipKind;
        match kind {
            ChipKind::Todo => self.open_menu(block, crate::menu::MenuKind::Todo, window, cx),
            ChipKind::Priority => {
                self.open_menu(block, crate::menu::MenuKind::Priority, window, cx)
            }
            ChipKind::Tags(n) => self.edit(cx, |e| e.open_tags(block, Some(n))),
            ChipKind::Planning(item) => self.pick_date(block, item, window, cx),
            ChipKind::Fold => {
                if !self.expanded.remove(&block) {
                    self.expanded.insert(block);
                }
                cx.notify();
            }
            ChipKind::Label => {}
        }
    }

    /// Alt+T / Alt+Shift+T on the heading the caret is under.
    fn cycle_todo(&mut self, forward: bool, cx: &mut Context<Self>) {
        let block = self.editor.sel.head.block;
        let now = chrono::Local::now().naive_local();
        self.edit(cx, |e| e.cycle_todo(block, forward, now));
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

    pub(crate) fn edit(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Editor)) {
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
        if down && !extend && self.editor.sel.is_empty() {
            let before = self.editor.version;
            if self.editor.leave_code() {
                self.changed(before, false, cx);
                return;
            }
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
        // Controls register themselves as they are drawn.
        folio_kit::Controls::clear(cx);
        let overlays = self.overlays(window, cx);
        let picker = self.picker_overlay(cx);
        let menu = self.menu_overlay(cx);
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
            .on_action(cx.listener(|v, _: &CycleTodo, _, cx| v.cycle_todo(true, cx)))
            .on_action(cx.listener(|v, _: &CycleTodoBack, _, cx| v.cycle_todo(false, cx)))
            .on_action(cx.listener(|v, _: &CyclePriority, _, cx| {
                let block = v.editor.sel.head.block;
                v.edit(cx, |e| e.cycle_priority(block, true))
            }))
            .on_action(cx.listener(|v, _: &EditTags, _, cx| {
                let block = v.editor.sel.head.block;
                v.edit(cx, |e| e.open_tags(block, None))
            }))
            .on_action(cx.listener(|v, _: &Schedule, window, cx| {
                v.pick_planning(folio_doc::PlanningKind::Scheduled, window, cx)
            }))
            .on_action(cx.listener(|v, _: &Deadline, window, cx| {
                v.pick_planning(folio_doc::PlanningKind::Deadline, window, cx)
            }))
            .on_action(cx.listener(|v, _: &InsertDate, window, cx| v.insert_date(window, cx)))
            .on_action(cx.listener(|v, _: &ToggleCheckbox, _, cx| {
                let block = v.editor.sel.head.block;
                v.toggle_checkbox(block, cx)
            }))
            .children(overlays)
            .children(picker)
            .children(menu)
    }
}
