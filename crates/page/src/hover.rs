//! The tint behind the setting under the pointer.
use super::view::TextPage;
use gpui::{Bounds, Context, Pixels, Point, point, px};
use org_text::Look;

/// How far the tint reaches past the text column at either side.
const BLEED: f32 = 8.;

impl TextPage {
    /// The pointer moved to `p` in the window, or left the page: tint the setting under it.
    pub(crate) fn hover(&mut self, p: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        self.pointer = p;
        let now = self.hovered_block();
        if now != self.hovered {
            self.hovered = now;
            cx.notify();
        }
    }

    /// The setting block under the pointer.
    fn hovered_block(&self) -> Option<usize> {
        let p = self.to_page(self.pointer?);
        let blocks = &self.layout.blocks;
        let k = blocks.partition_point(|b| b.top + b.height <= p.y);
        let b = blocks.get(k)?;
        let inside = b.top <= p.y && p.x >= px(-BLEED) && p.x <= self.layout.width + px(BLEED);
        (inside && b.place.look == Look::Setting).then_some(k)
    }

    /// The tint behind the setting under the pointer, in the page.
    pub(crate) fn hover_box(&self) -> Option<Bounds<Pixels>> {
        let b = self.layout.blocks.get(self.hovered_block()?)?;
        Some(Bounds::from_corners(
            point(px(-BLEED), b.top),
            point(self.layout.width + px(BLEED), b.top + b.height),
        ))
    }
}
