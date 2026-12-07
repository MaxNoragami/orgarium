//! The page on the text core: the note's text, its caret and selection,
//! and the keys and commands that edit it.
use super::auto_scroll::AutoScroll;
use super::blink::{Blink, Blinks};
use super::context::ContextMenu;
use super::layout::TextLayout;
use super::links::Links;
pub(crate) use super::mouse::MouseSelection;
use super::rows::Spot;
use crate::*;
use gpui::{
    Bounds, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Pixels, Point, Render, SharedString, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use org_text::{Dir, Granularity, Selection, TextEditor, Unit};
use std::time::{Duration, Instant};

/// Typing after this long a pause starts a new undo step.
const TYPING_PAUSE: Duration = Duration::from_millis(1000);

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
    /// The chips as the last frame painted them, once asked to record.
    pub(crate) painted_chips: Option<Painted>,
    /// The text as the last frame painted it, once asked to record: each piece with its color.
    pub(crate) painted_text: Option<Vec<(SharedString, gpui::Hsla)>>,
    pub(crate) picker_anchor: Point<Pixels>,
    /// The last priority key, up or not, and the input it came at.
    pub(crate) last_priority_key: Option<(bool, u64)>,
    /// Keystrokes and mouse presses so far, so a key knows whether anything came between it and the last.
    pub(crate) inputs: u64,
    _keystrokes: gpui::Subscription,
    pub(crate) marked: Option<std::ops::Range<usize>>,
    pub(crate) follow: bool,
    /// The caret stands at the end of its row, not the start of the next.
    pub(crate) affinity: bool,
    pub(crate) blink: Blink,
    pub(crate) auto_scroll: AutoScroll,
    /// The last press's unit and what it first selected, for Shift.
    pub(crate) unit: Option<(Granularity, std::ops::Range<usize>)>,
    pub(crate) context: Option<ContextMenu>,
    pub(crate) links: Links,
    /// Where the pointer is in the window while it is over the page, and the setting under it.
    pub(crate) pointer: Option<Point<Pixels>>,
    pub(crate) hovered: Option<usize>,
    /// The tint the last frame painted, in the page.
    pub(crate) painted_hover: Option<Bounds<Pixels>>,
    revision: u64,
    edited_at: Option<Instant>,
    pub(crate) fill_bg: bool,
    overlay_open: bool,
}

impl EventEmitter<PageEvent> for TextPage {}

impl Focusable for TextPage {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TextPage {
    pub fn new(text: impl Into<String>, cx: &mut Context<Self>) -> Self {
        let editor = TextEditor::new(text);
        let mut page = Self {
            revision: editor.note.revision(),
            editor,
            focus: cx.focus_handle(),
            layout: TextLayout::default(),
            bounds: Bounds::default(),
            column: px(0.),
            scroll: px(0.),
            goal_x: None,
            mouse_selection: None,
            menu: None,
            picker: None,
            painted_chips: None,
            painted_text: None,
            picker_anchor: Point::default(),
            last_priority_key: None,
            inputs: 0,
            _keystrokes: cx.observe_keystrokes(|v, _, _, _| v.inputs += 1),
            marked: None,
            follow: true,
            affinity: false,
            blink: Blink::default(),
            auto_scroll: AutoScroll::default(),
            unit: None,
            context: None,
            links: Links::default(),
            pointer: None,
            hovered: None,
            painted_hover: None,
            edited_at: None,
            fill_bg: true,
            overlay_open: false,
        };
        page.update_links();
        Blink::pause(&mut page, cx);
        page
    }

    /// Skip painting the page's own rectangular paper fill when embedded in a rounded shell.
    pub fn set_transparent(&mut self) {
        self.fill_bg = false;
    }

    /// Emit [`PageEvent::OverlayChanged`] whenever overlay presence flips.
    pub(crate) fn sync_overlay(&mut self, cx: &mut Context<Self>) {
        let open = self.has_overlay();
        if open != self.overlay_open {
            self.overlay_open = open;
            cx.emit(PageEvent::OverlayChanged(open));
        }
    }

    /// Whether the caret is drawn now, as it blinks (for tests and tools).
    pub fn caret_visible(&self) -> bool {
        self.blink.visible()
    }

    /// Record the chips each frame paints, for [`Self::chips_painted`].
    pub fn record_chips(&mut self) {
        self.painted_chips.get_or_insert_with(Vec::new);
    }

    /// The chips in the last frame since [`Self::record_chips`]: each label
    /// with its text and background colours as painted (for tests and tools).
    pub fn chips_painted(&self) -> &[(SharedString, gpui::Hsla, gpui::Hsla)] {
        self.painted_chips.as_deref().unwrap_or_default()
    }

    /// Record the text each frame paints, for [`Self::text_painted`].
    pub fn record_text(&mut self) {
        self.painted_text.get_or_insert_with(Vec::new);
    }

    /// The text in the last frame since [`Self::record_text`]: each piece of a painted row with the color its run paints it in (for tests and tools).
    pub fn text_painted(&self) -> &[(SharedString, gpui::Hsla)] {
        self.painted_text.as_deref().unwrap_or_default()
    }

    /// Whether the date picker is open (for tests and tools).
    pub fn is_picking(&self) -> bool {
        self.picker.is_some()
    }

    /// The caret as it stands, with its row affinity.
    pub(crate) fn head(&self) -> Spot {
        Spot {
            at: self.editor.sel.head,
            end: self.affinity,
        }
    }

    pub fn text(&self) -> &str {
        self.editor.text()
    }

    pub fn set_caret(&mut self, at: usize, cx: &mut Context<Self>) {
        self.select(Selection::caret(at), cx);
    }

    /// Apply sorted, non-overlapping byte-range edits as one undoable command, keeping the caret in place.
    pub fn apply_edits(
        &mut self,
        edits: &[(std::ops::Range<usize>, String)],
        cx: &mut Context<Self>,
    ) {
        if edits.is_empty() {
            return;
        }
        self.editor.apply_edits(edits);
        self.changed(false, cx);
    }

    /// Select `sel` as a key would, revealing at it rather than where the mouse last pressed.
    pub fn select(&mut self, sel: Selection, cx: &mut Context<Self>) {
        self.editor.set_selection(sel);
        self.changed(false, cx);
        self.follow = true;
    }

    /// After a change: reveal at the caret again, emit changes, reset blink, and redraw.
    /// Does not scroll the viewport; keyboard/caret actions opt into `self.follow = true`.
    pub(crate) fn changed(&mut self, keep_goal: bool, cx: &mut Context<Self>) {
        self.mouse_selection = None;
        if !keep_goal {
            self.goal_x = None;
        }
        self.affinity = false;
        self.unit = None;
        self.clear_hover_bar();
        self.update_links();
        let revision = self.editor.note.revision();
        if revision != self.revision {
            self.revision = revision;
            cx.emit(PageEvent::Changed(revision));
        }
        Blink::pause(self, cx);
        cx.notify();
    }

    fn vertical(&mut self, down: bool, extend: bool, cx: &mut Context<Self>) {
        let head = self.head();
        let goal = self
            .goal_x
            .unwrap_or_else(|| self.layout.caret_at(head).map_or(px(0.), |(p, _)| p.x));
        let len = self.text().len();
        let to = self
            .layout
            .vertical(head, goal, down)
            .unwrap_or(Spot::at(if down { len } else { 0 }));
        self.goal_x = Some(goal);
        self.move_to(to, extend, true, cx);
    }

    /// Put the head at `to`, keeping the anchor with `extend`.
    pub(crate) fn move_to(
        &mut self,
        to: Spot,
        extend: bool,
        keep_goal: bool,
        cx: &mut Context<Self>,
    ) {
        let anchor = if extend {
            self.editor.sel.anchor
        } else {
            to.at
        };
        self.editor.set_selection(Selection {
            anchor,
            head: to.at,
        });
        self.changed(keep_goal, cx);
        self.follow = true;
        self.affinity = to.end && self.editor.sel.head == to.at;
    }

    /// Home and End: the ends of the row as drawn, which on a wrapped
    /// paragraph are its soft wraps; else of the line.
    fn row_edge(&mut self, end: bool, extend: bool, cx: &mut Context<Self>) {
        let head = self.head();
        let ends = self.layout.row_ends(head);
        let to = match (end, ends.start, ends.end) {
            (false, Some(s), _) => Spot::at(s),
            (true, _, Some(e)) => Spot { at: e, end: true },
            (false, None, _) => Spot::at(self.editor.step(head.at, Dir::Back, Unit::Line)),
            (true, _, None) => Spot::at(self.editor.step(head.at, Dir::Forward, Unit::Line)),
        };
        self.move_to(to, extend, false, cx);
    }

    pub(crate) fn select_all(&mut self, cx: &mut Context<Self>) {
        let len = self.text().len();
        self.editor.set_selection(Selection {
            anchor: 0,
            head: len,
        });
        self.changed(false, cx);
        self.follow = true;
    }

    /// Typing after a pause starts a new undo step.
    pub(crate) fn before_edit(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        if self.edited_at.is_some_and(|t| now - t >= TYPING_PAUSE) {
            self.editor.break_undo_group();
        }
        self.edited_at = Some(now);
    }

    /// Run `f` on the editor as one edit, unless a popover is open. Keeps the current scroll position.
    pub(crate) fn edit(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut TextEditor)) {
        if self.has_overlay() {
            return;
        }
        self.before_edit(cx);
        f(&mut self.editor);
        self.marked = None;
        self.changed(false, cx);
    }

    /// Run `f` as a keyboard edit at the caret, bringing the caret back into view.
    pub(crate) fn edit_at_caret(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut TextEditor),
    ) {
        if self.has_overlay() {
            return;
        }
        self.edit(cx, f);
        self.follow = true;
    }

    pub(crate) fn copy(&mut self, cut: bool, cx: &mut Context<Self>) {
        let r = self.editor.sel.range();
        if r.is_empty() {
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(self.text()[r].to_owned()));
        if cut {
            self.edit_at_caret(cx, |e| e.delete(Dir::Back, Unit::Grapheme));
        }
    }

    pub(crate) fn paste(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
            self.edit_at_caret(cx, |e| e.type_text(&text));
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

/// Chips as painted: each label with its text and background colours.
pub(crate) type Painted = Vec<(SharedString, gpui::Hsla, gpui::Hsla)>;

impl Render for TextPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui_kit::Controls::clear(cx);
        let el = div()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .capture_any_mouse_down(cx.listener(|v, _, _, _| v.inputs += 1))
            .size_full()
            .when(self.fill_bg, |d| d.bg(style::paper()));
        let el = Self::moves(el, cx);
        let el = Self::link_actions(Self::edits(el, cx), cx);
        let el = Self::command_keys(el, cx);
        el.child(super::element::TextElement::new(cx.entity()))
            .children(self.menu_overlay(cx))
            .children(self.picker_overlay(cx))
            .children(self.context_overlay(cx))
            .children(self.link_overlay(window, cx))
    }
}

impl Blinks for TextPage {
    fn blink(&mut self) -> &mut Blink {
        &mut self.blink
    }
}

type Handler = fn(&mut TextPage, &mut Context<TextPage>);

fn bind<A: gpui::Action>(el: gpui::Div, cx: &mut Context<TextPage>, f: Handler) -> gpui::Div {
    el.on_action(cx.listener(move |v, _: &A, _, c| f(v, c)))
}

fn go(v: &mut TextPage, c: &mut Context<TextPage>, dir: Dir, unit: Unit, extend: bool) {
    v.editor.move_caret(dir, unit, extend);
    v.changed(false, c);
    v.follow = true;
}

impl TextPage {
    /// Keys that move the caret or the selection.
    fn moves(el: gpui::Div, cx: &mut Context<Self>) -> gpui::Div {
        use Dir::{Back, Forward};
        use Unit::{Document as D, Grapheme as G, Word as W};
        let el = bind::<Left>(el, cx, |v, c| go(v, c, Back, G, false));
        let el = bind::<Right>(el, cx, |v, c| go(v, c, Forward, G, false));
        let el = bind::<SelectLeft>(el, cx, |v, c| go(v, c, Back, G, true));
        let el = bind::<SelectRight>(el, cx, |v, c| go(v, c, Forward, G, true));
        let el = bind::<WordLeft>(el, cx, |v, c| go(v, c, Back, W, false));
        let el = bind::<WordRight>(el, cx, |v, c| go(v, c, Forward, W, false));
        let el = bind::<SelectWordLeft>(el, cx, |v, c| go(v, c, Back, W, true));
        let el = bind::<SelectWordRight>(el, cx, |v, c| go(v, c, Forward, W, true));
        let el = bind::<Home>(el, cx, |v, c| v.row_edge(false, false, c));
        let el = bind::<End>(el, cx, |v, c| v.row_edge(true, false, c));
        let el = bind::<SelectHome>(el, cx, |v, c| v.row_edge(false, true, c));
        let el = bind::<SelectEnd>(el, cx, |v, c| v.row_edge(true, true, c));
        let el = bind::<DocStart>(el, cx, |v, c| go(v, c, Back, D, false));
        let el = bind::<DocEnd>(el, cx, |v, c| go(v, c, Forward, D, false));
        let el = bind::<SelectDocStart>(el, cx, |v, c| go(v, c, Back, D, true));
        let el = bind::<SelectDocEnd>(el, cx, |v, c| go(v, c, Forward, D, true));
        let el = bind::<Up>(el, cx, |v, c| {
            if !v.completion_move(false, c) {
                v.vertical(false, false, c);
            }
        });
        let el = bind::<Down>(el, cx, |v, c| {
            if !v.completion_move(true, c) {
                v.vertical(true, false, c);
            }
        });
        let el = bind::<SelectUp>(el, cx, |v, c| v.vertical(false, true, c));
        let el = bind::<SelectDown>(el, cx, |v, c| v.vertical(true, true, c));
        bind::<SelectAll>(el, cx, TextPage::select_all)
    }

    /// Keys that change the text.
    fn edits(el: gpui::Div, cx: &mut Context<Self>) -> gpui::Div {
        use Dir::{Back, Forward};
        let el = bind::<Backspace>(el, cx, |v, c| {
            v.edit_at_caret(c, |e| e.delete(Back, Unit::Grapheme))
        });
        let el = bind::<Delete>(el, cx, |v, c| {
            v.edit_at_caret(c, |e| e.delete(Forward, Unit::Grapheme))
        });
        let el = bind::<DeleteWordBack>(el, cx, |v, c| {
            v.edit_at_caret(c, |e| e.delete(Back, Unit::Word))
        });
        let el = bind::<DeleteWordForward>(el, cx, |v, c| {
            v.edit_at_caret(c, |e| e.delete(Forward, Unit::Word))
        });
        let el = bind::<Enter>(el, cx, |v, c| {
            if !v.completion_accept(c) {
                v.edit_at_caret(c, TextEditor::enter);
            }
        });
        let el = bind::<LineBreak>(el, cx, |v, c| v.edit_at_caret(c, |e| e.type_text("\n")));
        let el = bind::<Indent>(el, cx, |v, c| {
            if v.completion_accept(c) {
                return;
            }
            if !v.shift_level(true, false, c) {
                v.edit_at_caret(c, |e| {
                    if !e.indent_items(false) {
                        e.type_text("  ");
                    }
                })
            }
        });
        let el = bind::<Outdent>(el, cx, |v, c| {
            if !v.shift_level(false, false, c) {
                v.edit_at_caret(c, |e| _ = e.indent_items(true))
            }
        });
        let el = bind::<Undo>(el, cx, |v, c| v.edit_at_caret(c, |e| _ = e.undo()));
        let el = bind::<Redo>(el, cx, |v, c| v.edit_at_caret(c, |e| _ = e.redo()));
        let el = bind::<Bold>(el, cx, |v, c| v.edit_at_caret(c, |e| e.toggle_mark('*')));
        let el = bind::<Italic>(el, cx, |v, c| v.edit_at_caret(c, |e| e.toggle_mark('/')));
        let el = bind::<Underline>(el, cx, |v, c| v.edit_at_caret(c, |e| e.toggle_mark('_')));
        let el = bind::<Code>(el, cx, |v, c| v.edit_at_caret(c, |e| e.toggle_mark('~')));
        let el = bind::<Strike>(el, cx, |v, c| v.edit_at_caret(c, |e| e.toggle_mark('+')));
        let el = bind::<Copy>(el, cx, |v, c| v.copy(false, c));
        let el = bind::<Cut>(el, cx, |v, c| v.copy(true, c));
        bind::<Paste>(el, cx, |v, c| v.paste(c))
    }
}
