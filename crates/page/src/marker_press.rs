//! Unified O(log N) hit-test and dispatch for interactive chips, pills, and gutter checkboxes.
use super::pills::pill_rects_sized;
use super::runs::PillAction;
use super::view::TextPage;
use crate::chips::ChipKind;
use crate::menu::MenuKind;
use crate::picker::PickTarget;
use gpui::{Context, Pixels, Point, Window, point, px};
use org_model::Timestamp;
use org_text::{DecoKind, Selection, Widget};

enum Target {
    Menu {
        block: usize,
        kind: MenuKind,
    },
    Date {
        target: PickTarget,
        stamp: Timestamp,
        anchor: Point<Pixels>,
    },
    Checkbox(usize),
    Caret(usize),
}

impl TextPage {
    /// Hit-test interactive targets (chips, date pills, checkboxes, setting keys) in one O(log N) block lookup.
    pub(crate) fn target_press(
        &mut self,
        p: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(hit) = self.hit_target(self.to_page(p)) else {
            return false;
        };
        match hit {
            Target::Menu { block, kind } => self.open_menu(block, kind, window, cx),
            Target::Date {
                target,
                stamp,
                anchor,
            } => {
                self.picker_anchor = anchor;
                self.open_picker(target, stamp, window, cx);
            }
            Target::Checkbox(i) => self.edit(cx, |e| _ = e.toggle_checkbox(i)),
            Target::Caret(at) => {
                self.editor.set_selection(Selection::caret(at));
                self.changed(false, cx);
            }
        }
        true
    }

    fn hit_target(&self, p: Point<Pixels>) -> Option<Target> {
        let blocks = &self.layout.blocks;
        let i = blocks.partition_point(|b| b.top + b.height <= p.y);
        let b = blocks.get(i)?;
        if p.y < b.top {
            return None;
        }
        let local = p - point(px(0.), b.top);
        // 1. Out-of-line chips: TODO/priority menus, tags, and setting keys.
        for c in &b.chips {
            if !c.bounds.contains(&local) {
                continue;
            }
            if let Some(kind) = MenuKind::from_chip(&c.kind) {
                return Some(Target::Menu { block: i, kind });
            }
            match c.kind {
                ChipKind::Tags(n) => return tag_start(&self.editor.note, i, n).map(Target::Caret),
                ChipKind::Key => {
                    let x = local.x - c.bounds.origin.x - px(crate::chips::text_pad());
                    return c.source.as_ref().map(|r| {
                        let name = key_name(r.clone(), self.text(), b.source.start);
                        let rest = &self.text()[b.source.start + name..b.source.start + r.end];
                        let len = rest
                            .trim_end()
                            .strip_suffix(':')
                            .map_or(rest.len(), str::len);
                        Target::Caret(b.source.start + name + shown_letter(&c.label, x).min(len))
                    });
                }
                _ => {}
            }
        }
        // 2. Inline date / planning pills (same rects that paint them).
        for pill in &b.pills {
            let Some(action) = &pill.action else {
                continue;
            };
            let Some(r) = pill_rects_sized(b, pill.range.clone(), pill.chip_sized, pill.pad)
                .into_iter()
                .find(|r| r.contains(&p))
            else {
                continue;
            };
            let (target, stamp) = match action {
                PillAction::Date(stamp) => (
                    PickTarget::Source {
                        start: b.source.start + pill.source.start,
                        end: b.source.start + pill.source.end,
                    },
                    stamp.clone(),
                ),
                PillAction::Planning(kind, stamp) => (
                    PickTarget::Planning {
                        heading: self.editor.heading_of(i)?,
                        kind: *kind,
                    },
                    stamp.clone(),
                ),
            };
            return Some(Target::Date {
                target,
                stamp,
                anchor: point(r.left(), r.bottom() + px(4.)),
            });
        }
        // 3. Margin checkbox.
        if let Some(g) = &b.gutter
            && g.checkbox
            && (local.x - g.center.x).abs() <= px(12.)
            && (local.y - g.center.y).abs() <= px(12.)
        {
            return Some(Target::Checkbox(i));
        }
        // 4. Empty setting row (click beside key/filetags opens the value).
        if b.shown.text.is_empty()
            && let Some(k) = b.chips.iter().find(|c| c.kind == ChipKind::Key)
        {
            return k
                .source
                .as_ref()
                .map(|r| Target::Caret(b.source.start + r.end));
        }
        None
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
