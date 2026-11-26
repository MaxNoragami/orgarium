//! Platform text input (typing and IME) for the page.
//!
//! The platform sees the caret's block as the text buffer; offsets are
//! UTF-16 within that block's model text.
use crate::view::PageView;
use folio_edit::{Dir, Pos, Selection, Unit};
use gpui::{Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window, px, size};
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

impl PageView {
    fn head_text(&self) -> &str {
        &self.editor.rich(self.editor.sel.head.block).text
    }

    fn range_from_utf16(&self, r: &Range<usize>) -> Range<usize> {
        let t = self.head_text();
        from_utf16(t, r.start)..from_utf16(t, r.end)
    }

    fn range_to_utf16(&self, r: &Range<usize>) -> Range<usize> {
        let t = self.head_text();
        to_utf16(t, r.start)..to_utf16(t, r.end)
    }

    /// Replace `range` (UTF-16, in the caret's block), the composition, or
    /// the selection with `text`. Returns the model start of the insertion.
    fn replace(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        cx: &mut Context<Self>,
    ) -> usize {
        let block = self.editor.sel.head.block;
        let target = range.map(|r| self.range_from_utf16(&r)).or_else(|| {
            self.marked
                .as_ref()
                .filter(|(b, _)| *b == block)
                .map(|(_, r)| r.clone())
        });
        if let Some(r) = target {
            self.editor.set_selection(Selection {
                anchor: Pos::new(block, r.start),
                head: Pos::new(block, r.end),
            });
        }
        let start = self.editor.sel.start().offset;
        let before = self.editor.version;
        if text.is_empty() {
            if !self.editor.sel.is_empty() {
                self.editor.delete(Dir::Back, Unit::Grapheme);
            }
        } else {
            self.editor.type_text(text);
        }
        self.changed(before, false, cx);
        start
    }
}

impl EntityInputHandler for PageView {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let r = self.range_from_utf16(&range);
        actual.replace(self.range_to_utf16(&r));
        Some(self.head_text()[r].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let sel = self.editor.sel;
        let r = if sel.anchor.block == sel.head.block {
            sel.start().offset..sel.end().offset
        } else {
            sel.head.offset..sel.head.offset
        };
        Some(UTF16Selection {
            range: self.range_to_utf16(&r),
            reversed: sel.head < sel.anchor,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let (b, r) = self.marked.as_ref()?;
        (*b == self.editor.sel.head.block).then(|| self.range_to_utf16(r))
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
        self.replace(range, text, cx);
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
        let start = self.replace(range, text, cx);
        let block = self.editor.sel.head.block;
        self.marked = (!text.is_empty()).then(|| (block, start..start + text.len()));
        if let Some(sel) = selected {
            let a = start + from_utf16(text, sel.start);
            let b = start + from_utf16(text, sel.end);
            self.editor.set_selection(Selection {
                anchor: Pos::new(block, a),
                head: Pos::new(block, b),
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
        let r = self.range_from_utf16(&range);
        let block = self.editor.sel.head.block;
        let (a, h) = self.layout.caret(Pos::new(block, r.start))?;
        let (b, _) = self.layout.caret(Pos::new(block, r.end))?;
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
        let pos = self
            .layout
            .hit(&self.editor, self.to_page(p), crate::layout::Bias::Nearest);
        (pos.block == self.editor.sel.head.block).then(|| to_utf16(self.head_text(), pos.offset))
    }
}
