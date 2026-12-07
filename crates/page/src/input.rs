//! Typing and IME. The platform sees the whole note as one text; offsets it uses are UTF-16.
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

    /// Replace `range`, the composition or the selection with `text`, ending the composition; returns where it starts.
    fn put(&mut self, range: Option<Range<usize>>, text: &str, cx: &mut Context<Self>) -> usize {
        self.before_edit(cx);
        let marked = self.marked.take();
        if let Some(r) = range.map(|r| self.from16(&r)).or(marked) {
            self.editor.set_selection(Selection {
                anchor: r.start,
                head: r.end,
            });
        }
        let start = if text.is_empty() {
            let start = self.editor.sel.range().start;
            if !self.editor.sel.is_empty() {
                self.editor
                    .delete(org_text::Dir::Back, org_text::Unit::Grapheme);
            }
            start
        } else {
            self.editor.type_text(text);
            self.editor.sel.head.saturating_sub(text.len())
        };
        self.changed(false, cx);
        self.follow = true;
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

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        self.update_links();
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.has_overlay() {
            self.put(range, text, cx);
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.has_overlay() {
            return;
        }
        let start = self.put(range, text, cx);
        self.marked = (!text.is_empty()).then(|| start..start + text.len());
        if let Some(sel) = selected {
            self.editor.set_selection(Selection {
                anchor: start + from_utf16(text, sel.start),
                head: start + from_utf16(text, sel.end),
            });
        }
        self.update_links();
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
        if r.is_empty() {
            let at = if r.start == self.head().at {
                self.head()
            } else {
                Spot::at(r.start)
            };
            let (p, h) = self.layout.caret_at(at)?;
            return Some(Bounds::new(self.to_window(p), size(px(1.), h)));
        }
        let all = px(f32::MIN)..px(f32::MAX);
        let first = self.layout.selection(r, &all).into_iter().next()?;
        Some(Bounds::new(self.to_window(first.origin), first.size))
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
