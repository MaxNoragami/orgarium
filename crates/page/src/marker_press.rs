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
            let key = b.chips.iter().find(|c| c.kind == ChipKind::Key);
            let at = match (tag, key) {
                (Some(n), _) => tag_start(&self.editor.note, i, n),
                (None, Some(k)) if k.bounds.contains(&local) => {
                    let x = local.x - k.bounds.origin.x - px(crate::chips::text_pad());
                    let name = k.label.closest_index_for_x(x);
                    k.source.as_ref().map(|r| {
                        b.source.start + key_name(r.clone(), self.text(), b.source.start) + name
                    })
                }
                (None, Some(k))
                    if b.lines.is_empty() && local.y >= px(0.) && local.y < b.height =>
                {
                    k.source.as_ref().map(|r| b.source.start + r.end)
                }
                _ => None,
            };
            if let Some(at) = at {
                self.editor.set_selection(Selection::caret(at));
                self.changed(false, cx);
                return true;
            }
        }
        false
    }
}

/// Where the name starts in a setting's key at `key`, counted from its block's start at `base`: after its indent and `#+`.
fn key_name(key: std::ops::Range<usize>, text: &str, base: usize) -> usize {
    let line = &text[base + key.start..base + key.end];
    key.start + line.len() - line.trim_start_matches([' ', '\t']).len() + 2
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
