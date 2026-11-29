//! The page on the text core: the note's text, its caret and selection,
//! and the keys and commands that edit it.
use super::layout::TextLayout;
use crate::picker_view::PickerOverlay;
use crate::*;
use gpui::{
    Bounds, ClipboardItem, Context, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Pixels, Point, Render, Styled, Window, div, px,
};
use org_text::{Dir, Reveal, Selection, TextEditor, Unit};

pub struct TextPage {
    pub editor: TextEditor,
    pub(crate) focus: FocusHandle,
    pub(crate) layout: TextLayout,
    pub(crate) bounds: Bounds<Pixels>,
    pub(crate) column: Pixels,
    pub(crate) scroll: Pixels,
    pub(crate) goal_x: Option<Pixels>,
    pub(crate) mouse_selection: Option<MouseSelection>,
    pub(crate) menu: Option<crate::menu::Menu>,
    pub(crate) picker: Option<crate::picker::Picker>,
    pub(crate) picker_anchor: Point<Pixels>,
    pub(crate) marked: Option<std::ops::Range<usize>>,
    pub(crate) follow: bool,
}

pub(crate) struct MouseSelection {
    pub reveal: Reveal,
    pub last: Option<Point<Pixels>>,
}

impl Focusable for TextPage {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TextPage {
    pub fn new(text: impl Into<String>, cx: &mut Context<Self>) -> Self {
        Self {
            editor: TextEditor::new(text),
            focus: cx.focus_handle(),
            layout: TextLayout::default(),
            bounds: Bounds::default(),
            column: px(0.),
            scroll: px(0.),
            goal_x: None,
            mouse_selection: None,
            menu: None,
            picker: None,
            picker_anchor: Point::default(),
            marked: None,
            follow: true,
        }
    }

    pub fn text(&self) -> &str {
        self.editor.text()
    }

    /// After a key or edit: reveal at the caret again, keep it in view and redraw.
    pub(crate) fn changed(&mut self, keep_goal: bool, cx: &mut Context<Self>) {
        self.mouse_selection = None;
        if !keep_goal {
            self.goal_x = None;
        }
        self.follow = true;
        cx.notify();
    }

    pub(crate) fn mouse_down(&mut self, p: Point<Pixels>, extend: bool, cx: &mut Context<Self>) {
        let at = self.layout.hit(self.to_page(p));
        let old = self.editor.sel;
        self.editor.set_selection(Selection {
            anchor: if extend { old.anchor } else { at },
            head: at,
        });
        let head = self.editor.sel.head;
        let mut reveal = self.editor.note.reveal_in(self.editor.sel.range());
        let between = old.head.min(head)..old.head.max(head);
        if !extend
            && old.is_empty()
            && reveal.is_subset(&self.layout.revealed)
            && self.text().get(between).is_some_and(|s| !s.contains('\n'))
        {
            reveal.extend(&self.layout.revealed);
        }
        self.mouse_selection = Some(MouseSelection {
            reveal,
            last: Some(p),
        });
        self.goal_x = None;
        self.follow = false;
        cx.notify();
    }

    pub(crate) fn mouse_drag(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) {
        let page_point = self.to_page(p);
        let Some(mouse) = self.mouse_selection.as_mut() else {
            return;
        };
        if mouse.last.is_none() || mouse.last == Some(p) {
            return;
        }
        mouse.last = Some(p);
        let old = self.editor.sel;
        self.editor.set_selection(Selection {
            anchor: old.anchor,
            head: self.layout.hit(page_point),
        });
        if self.editor.sel != old {
            mouse.reveal = self.editor.note.reveal_in(self.editor.sel.range());
            cx.notify();
        }
    }

    pub(crate) fn mouse_up(&mut self) {
        if let Some(mouse) = self.mouse_selection.as_mut() {
            mouse.last = None;
        }
    }

    fn vertical(&mut self, down: bool, extend: bool, cx: &mut Context<Self>) {
        let head = self.editor.sel.head;
        let goal = self
            .goal_x
            .unwrap_or_else(|| self.layout.caret(head).map_or(px(0.), |(p, _)| p.x));
        let to = self.layout.vertical(head, goal, down).unwrap_or(if down {
            self.text().len()
        } else {
            0
        });
        let anchor = if extend { self.editor.sel.anchor } else { to };
        self.editor.set_selection(Selection { anchor, head: to });
        self.goal_x = Some(goal);
        self.changed(true, cx);
    }

    pub(crate) fn edit(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut TextEditor)) {
        f(&mut self.editor);
        self.marked = None;
        self.changed(false, cx);
    }

    fn copy(&mut self, cut: bool, cx: &mut Context<Self>) {
        let r = self.editor.sel.range();
        if r.is_empty() {
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(self.text()[r].to_owned()));
        if cut {
            self.edit(cx, |e| e.delete(Dir::Back, Unit::Grapheme));
        }
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
            self.edit(cx, |e| e.type_text(&text));
        }
    }

    pub(crate) fn to_page(&self, p: gpui::Point<Pixels>) -> gpui::Point<Pixels> {
        gpui::point(
            p.x - self.bounds.left() - self.column,
            p.y - self.bounds.top() + self.scroll,
        )
    }

    pub(crate) fn to_window(&self, p: gpui::Point<Pixels>) -> gpui::Point<Pixels> {
        gpui::point(
            p.x + self.bounds.left() + self.column,
            p.y + self.bounds.top() - self.scroll,
        )
    }
}

impl Render for TextPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let el = div()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .bg(style::paper());
        let el = Self::moves(el, cx);
        let el = Self::edits(el, cx);
        el.child(super::element::TextElement::new(cx.entity()))
            .children(self.menu_overlay(cx))
            .children(self.picker_overlay(cx))
    }
}

type Handler = fn(&mut TextPage, &mut Context<TextPage>);

fn bind<A: gpui::Action>(el: gpui::Div, cx: &mut Context<TextPage>, f: Handler) -> gpui::Div {
    el.on_action(cx.listener(move |v, _: &A, _, c| f(v, c)))
}

fn go(v: &mut TextPage, c: &mut Context<TextPage>, dir: Dir, unit: Unit, extend: bool) {
    v.editor.move_caret(dir, unit, extend);
    v.changed(false, c);
}

impl TextPage {
    /// Keys that move the caret or the selection.
    fn moves(el: gpui::Div, cx: &mut Context<Self>) -> gpui::Div {
        use Dir::{Back, Forward};
        use Unit::{Document as D, Grapheme as G, Line as L, Word as W};
        let el = bind::<Left>(el, cx, |v, c| go(v, c, Back, G, false));
        let el = bind::<Right>(el, cx, |v, c| go(v, c, Forward, G, false));
        let el = bind::<SelectLeft>(el, cx, |v, c| go(v, c, Back, G, true));
        let el = bind::<SelectRight>(el, cx, |v, c| go(v, c, Forward, G, true));
        let el = bind::<WordLeft>(el, cx, |v, c| go(v, c, Back, W, false));
        let el = bind::<WordRight>(el, cx, |v, c| go(v, c, Forward, W, false));
        let el = bind::<SelectWordLeft>(el, cx, |v, c| go(v, c, Back, W, true));
        let el = bind::<SelectWordRight>(el, cx, |v, c| go(v, c, Forward, W, true));
        let el = bind::<Home>(el, cx, |v, c| go(v, c, Back, L, false));
        let el = bind::<End>(el, cx, |v, c| go(v, c, Forward, L, false));
        let el = bind::<SelectHome>(el, cx, |v, c| go(v, c, Back, L, true));
        let el = bind::<SelectEnd>(el, cx, |v, c| go(v, c, Forward, L, true));
        let el = bind::<DocStart>(el, cx, |v, c| go(v, c, Back, D, false));
        let el = bind::<DocEnd>(el, cx, |v, c| go(v, c, Forward, D, false));
        let el = bind::<SelectDocStart>(el, cx, |v, c| go(v, c, Back, D, true));
        let el = bind::<SelectDocEnd>(el, cx, |v, c| go(v, c, Forward, D, true));
        let el = bind::<Up>(el, cx, |v, c| v.vertical(false, false, c));
        let el = bind::<Down>(el, cx, |v, c| v.vertical(true, false, c));
        let el = bind::<SelectUp>(el, cx, |v, c| v.vertical(false, true, c));
        let el = bind::<SelectDown>(el, cx, |v, c| v.vertical(true, true, c));
        bind::<SelectAll>(el, cx, |v, c| {
            let len = v.text().len();
            v.editor.set_selection(Selection {
                anchor: 0,
                head: len,
            });
            v.changed(false, c)
        })
    }

    /// Keys that change the text.
    fn edits(el: gpui::Div, cx: &mut Context<Self>) -> gpui::Div {
        use Dir::{Back, Forward};
        let el = bind::<Backspace>(el, cx, |v, c| v.edit(c, |e| e.delete(Back, Unit::Grapheme)));
        let el = bind::<Delete>(el, cx, |v, c| {
            v.edit(c, |e| e.delete(Forward, Unit::Grapheme))
        });
        let el = bind::<DeleteWordBack>(el, cx, |v, c| v.edit(c, |e| e.delete(Back, Unit::Word)));
        let el =
            bind::<DeleteWordForward>(el, cx, |v, c| v.edit(c, |e| e.delete(Forward, Unit::Word)));
        let el = bind::<Enter>(el, cx, |v, c| v.edit(c, TextEditor::enter));
        let el = bind::<LineBreak>(el, cx, |v, c| v.edit(c, |e| e.type_text("\n")));
        let el = bind::<Indent>(el, cx, |v, c| {
            v.edit(c, |e| {
                if !e.indent_items(false) {
                    e.type_text("  ");
                }
            })
        });
        let el = bind::<Outdent>(el, cx, |v, c| v.edit(c, |e| _ = e.indent_items(true)));
        let el = bind::<Undo>(el, cx, |v, c| v.edit(c, |e| _ = e.undo()));
        let el = bind::<Redo>(el, cx, |v, c| v.edit(c, |e| _ = e.redo()));
        let el = bind::<Bold>(el, cx, |v, c| v.edit(c, |e| e.toggle_mark('*')));
        let el = bind::<Italic>(el, cx, |v, c| v.edit(c, |e| e.toggle_mark('/')));
        let el = bind::<Underline>(el, cx, |v, c| v.edit(c, |e| e.toggle_mark('_')));
        let el = bind::<Code>(el, cx, |v, c| v.edit(c, |e| e.toggle_mark('~')));
        let el = bind::<Strike>(el, cx, |v, c| v.edit(c, |e| e.toggle_mark('+')));
        let el = bind::<Copy>(el, cx, |v, c| v.copy(false, c));
        let el = bind::<Cut>(el, cx, |v, c| v.copy(true, c));
        bind::<Paste>(el, cx, |v, c| v.paste(c))
    }
}
