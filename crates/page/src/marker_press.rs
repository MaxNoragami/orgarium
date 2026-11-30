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
                    k.source.as_ref().map(|r| {
                        let name = key_name(r.clone(), self.text(), b.source.start);
                        let rest = &self.text()[b.source.start + name..b.source.start + r.end];
                        let len = rest
                            .trim_end()
                            .strip_suffix(':')
                            .map_or(rest.len(), str::len);
                        b.source.start + name + shown_letter(&k.label, x).min(len)
                    })
                }
                (None, Some(k))
                    if b.shown.text.is_empty() && local.y >= px(0.) && local.y < b.height =>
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

/// The letter of a key's label nearest `x`, counted in the key's own text: a label cut with an ellipsis shows the key's first letters, and the ellipsis stands for the rest, so a click on it is past every letter.
fn shown_letter(label: &gpui::ShapedLine, x: Pixels) -> usize {
    let i = label.closest_index_for_x(x);
    let text = label.text.as_ref();
    match text.strip_suffix('\u{2026}') {
        Some(cut) if i > cut.len() => usize::MAX,
        _ => i,
    }
}

/// Where the name starts in a setting's key at `key`, counted from its block's start at `base`: after its indent and `#+`.
fn key_name(key: std::ops::Range<usize>, text: &str, base: usize) -> usize {
    let line = &text[base + key.start..base + key.end];
    key.start + line.len() - line.trim_start_matches([' ', '\t']).len() + 2
}

/// Where the name of tag `n` of `block` starts: past the colons before it in its chip's text.
fn tag_start(note: &org_text::Note, block: usize, n: usize) -> Option<usize> {
    let decos = note.decorations(block).into_iter();
    let (range, name) = decos
        .filter_map(|d| match d.kind {
            DecoKind::Widget {
                widget: Widget::Tag(name),
                ..
            } => Some((d.range, name)),
            _ => None,
        })
        .nth(n)?;
    Some(range.start + note.text()[range].find(name.as_str())?)
}
