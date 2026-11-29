//! Typing and IME. The platform sees the whole note as one text; offsets
//! it uses are UTF-16.
use super::rows::Spot;
use super::view::TextPage;
use gpui::{Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window, px, size};
use org_text::Selection;
use std::ops::Range;

fn to_utf16(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())].encode_utf16().count()
}

fn from_utf16(text: &str, offset: usize) -> usize {
    let mut units = 0;
    for (i, c) in text.char_indices() {
        if units >= offset {
            return i;
        }
        units += c.len_utf16();
    }
    text.len()
}

impl TextPage {
    fn from16(&self, r: &Range<usize>) -> Range<usize> {
        let t = self.text();
        from_utf16(t, r.start)..from_utf16(t, r.end)
    }

    fn to16(&self, r: &Range<usize>) -> Range<usize> {
        let t = self.text();
        to_utf16(t, r.start)..to_utf16(t, r.end)
    }

    /// Replace `range`, the composition or the selection with `text`;
    /// returns where it starts.
    fn put(&mut self, range: Option<Range<usize>>, text: &str, cx: &mut Context<Self>) -> usize {
        self.before_edit(cx);
        if let Some(r) = range
            .map(|r| self.from16(&r))
            .or_else(|| self.marked.clone())
        {
            self.editor.set_selection(Selection {
                anchor: r.start,
                head: r.end,
            });
        }
        let start = self.editor.sel.range().start;
        if text.is_empty() {
            if !self.editor.sel.is_empty() {
                self.editor
                    .delete(org_text::Dir::Back, org_text::Unit::Grapheme);
            }
        } else {
            self.editor.type_text(text);
        }
        self.changed(false, cx);
        start
    }
}

impl EntityInputHandler for TextPage {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let r = self.from16(&range);
        actual.replace(self.to16(&r));
        Some(self.text()[r].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let sel = self.editor.sel;
        Some(UTF16Selection {
            range: self.to16(&sel.range()),
            reversed: sel.head < sel.anchor,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|r| self.to16(r))
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.marked = None;
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.put(range, text, cx);
        self.marked = None;
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let start = self.put(range, text, cx);
        self.marked = (!text.is_empty()).then(|| start..start + text.len());
        if let Some(sel) = selected {
            self.editor.set_selection(Selection {
                anchor: start + from_utf16(text, sel.start),
                head: start + from_utf16(text, sel.end),
            });
        }
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let r = self.from16(&range);
        let head = self.head();
        let side = |at: usize, end: bool| {
            if at == head.at {
                head
            } else {
                Spot { at, end }
            }
        };
        let (a, h) = self.layout.caret_at(side(r.start, false))?;
        let (b, _) = self.layout.caret_at(side(r.end, !r.is_empty()))?;
        let width = if b.y == a.y {
            (b.x - a.x).max(px(1.))
        } else {
            px(1.)
        };
        Some(Bounds::new(self.to_window(a), size(width, h)))
    }

    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let at = self.layout.hit_spot(self.to_page(p)).at;
        Some(to_utf16(self.text(), at))
    }
}
