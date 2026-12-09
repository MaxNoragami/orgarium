use super::view::TextPage;
use gpui::{Bounds, Context, Pixels, Point, point, px};
use org_text::Look;

const BLEED: f32 = 8.;

impl TextPage {
    pub(crate) fn hover(&mut self, p: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        self.pointer = p;
        if self.hovered_block() != self.hovered {
            cx.notify();
        }
    }

    fn hovered_block(&self) -> Option<usize> {
        let p = self.to_page(self.pointer?);
        let blocks = &self.layout.blocks;
        let k = blocks.partition_point(|b| b.top + b.height <= p.y);
        let b = blocks.get(k)?;
        let inside = b.top <= p.y && p.x >= px(-BLEED) && p.x <= self.layout.width + px(BLEED);
        (inside && b.place.look == Look::Setting).then_some(k)
    }

    pub(crate) fn paint_hover(&mut self) -> Option<Bounds<Pixels>> {
        self.hovered = self.hovered_block();
        let b = self.layout.blocks.get(self.hovered?)?;
        self.painted_hover = Some(Bounds::from_corners(
            point(px(-BLEED), b.top),
            point(self.layout.width + px(BLEED), b.top + b.height),
        ));
        self.painted_hover
    }
}
