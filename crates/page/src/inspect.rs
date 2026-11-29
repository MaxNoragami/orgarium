//! What tests, playbooks and tools read from the page: layout, chips,
//! popovers, shown text, and positions.
use crate::layout::PageLayout;
use crate::view::PageView;
use gpui::{Context, Pixels, Point, point, px};
use org_edit::{Pos, Selection};

impl PageView {
    /// The date the picker is editing, as Org (for tests and tools).
    pub fn picking(&self) -> Option<String> {
        self.picker
            .as_ref()
            .map(|p| org_syntax::write_timestamp(&p.stamp))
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
                ChipKind::Lang => "lang",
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

    /// The open picker's warning line, if it shows one.
    pub fn picker_warning(&self) -> Option<&'static str> {
        self.picker.as_ref()?.warning()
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
}
