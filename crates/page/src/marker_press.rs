//! Gutter and tag actions on source offsets.
use super::view::TextPage;
use crate::chips::ChipKind;
use gpui::{Context, Pixels, Point, point, px};
use org_text::{DecoKind, Selection, Widget};

impl TextPage {
    pub(crate) fn marker_press(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let p = self.to_page(p);
        for (i, b) in self.layout.blocks.iter().enumerate() {
            let local = p - point(px(0.), b.top);
            if let Some(g) = &b.gutter
                && g.checkbox
                && (local.x - g.center.x).abs() <= px(12.)
                && (local.y - g.center.y).abs() <= px(12.)
            {
                self.edit(cx, |e| _ = e.toggle_checkbox(i));
                return true;
            }
            let tag = b.chips.iter().find_map(|c| match c.kind {
                ChipKind::Tags(n) if c.bounds.contains(&local) => Some(n),
                _ => None,
            });
            if let Some(n) = tag
                && let Some(at) = tag_start(&self.editor.note, i, n)
            {
                self.editor.set_selection(Selection::caret(at));
                self.changed(false, cx);
                return true;
            }
        }
        false
    }
}

fn tag_start(note: &org_text::Note, block: usize, n: usize) -> Option<usize> {
    note.decorations(block)
        .into_iter()
        .filter(|d| {
            matches!(
                d.kind,
                DecoKind::Widget {
                    widget: Widget::Tag(_),
                    ..
                }
            )
        })
        .nth(n)
        .map(|d| d.range.start + 1)
}
