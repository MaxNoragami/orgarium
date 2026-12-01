//! Pressing, dragging and releasing the mouse over the text: the click
//! count picks the unit, a drag extends by that unit from the one first
//! selected, Shift extends the last one, and a drag past an edge scrolls.
use super::auto_scroll::{AutoScroll, AutoScrolls};
use super::blink::Blink;
use super::rows::Spot;
use super::view::TextPage;
use gpui::{Context, Pixels, Point};
use org_text::{Granularity, Reveal, Selection, spanning};
use std::ops::Range;

pub(crate) struct MouseSelection {
    pub reveal: Reveal,
    pub last: Option<Point<Pixels>>,
    pub unit: Granularity,
    /// The unit the press selected; a drag keeps it whole.
    pub origin: Range<usize>,
    /// The pointer moved since the press: a drag, not a click.
    pub dragged: bool,
    /// The selection changed since what it reveals was worked out.
    pub stale: bool,
    /// What the drag revealed at this place of the pointer, and whether that went round, after which the drag keeps all of it open until the button is released.
    pub seen: Vec<Reveal>,
    pub frozen: bool,
}

impl TextPage {
    /// The `g` around page point `p`, which lands at `spot`.
    fn unit_at_point(&self, p: Point<Pixels>, spot: Spot, g: Granularity) -> Range<usize> {
        match g {
            Granularity::Grapheme => spot.at..spot.at,
            Granularity::Word => {
                let hit = self.layout.char_at(p).unwrap_or(spot.at..spot.at);
                self.editor.word_around(hit)
            }
            g => self.editor.unit_at(spot.at, g),
        }
    }

    /// What Shift extends: the last press's unit while the selection
    /// still holds it, else the selection's anchor.
    fn extending(&self) -> (Granularity, Range<usize>) {
        let r = self.editor.sel.range();
        let anchor = self.editor.sel.anchor;
        self.unit
            .clone()
            .filter(|(g, o)| *g != Granularity::Grapheme && r.start <= o.start && o.end <= r.end)
            .unwrap_or((Granularity::Grapheme, anchor..anchor))
    }

    pub(crate) fn mouse_down(
        &mut self,
        p: Point<Pixels>,
        extend: bool,
        clicks: usize,
        cx: &mut Context<Self>,
    ) {
        let page = self.to_page(p);
        let spot = self.layout.hit_spot(page);
        let old = self.editor.sel;
        let (unit, origin) = if extend {
            self.extending()
        } else {
            let g = Granularity::of_clicks(clicks);
            (g, self.unit_at_point(page, spot, g))
        };
        self.editor.set_selection(if extend {
            spanning(origin.clone(), self.unit_at_point(page, spot, unit))
        } else {
            Selection {
                anchor: origin.start,
                head: origin.end,
            }
        });
        let head = self.editor.sel.head;
        let mut reveal = self.editor.note.reveal_in(self.editor.sel.range());
        let between = old.head.min(head)..old.head.max(head);
        if !extend
            && old.is_empty()
            && self.editor.sel.is_empty()
            && reveal.is_subset(&self.layout.revealed)
            && self.text().get(between).is_some_and(|s| !s.contains('\n'))
        {
            reveal.extend(&self.layout.revealed);
        }
        self.unit = Some((unit, origin.clone()));
        self.mouse_selection = Some(MouseSelection {
            reveal,
            last: Some(p),
            unit,
            origin,
            dragged: false,
            stale: false,
            seen: Vec::new(),
            frozen: false,
        });
        self.goal_x = None;
        self.follow = false;
        self.affinity = spot.end && head == spot.at;
        self.update_links();
        Blink::pause(self, cx);
        cx.notify();
    }

    pub(crate) fn mouse_drag(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(mouse) = self.mouse_selection.as_mut() else {
            return;
        };
        if mouse.last.is_none() || mouse.last == Some(p) {
            return;
        }
        mouse.last = Some(p);
        mouse.dragged = true;
        self.select_to(p, cx);
        let bounds = self.bounds;
        AutoScroll::follow(self, p, bounds, cx);
    }

    /// The selection a drag makes with the pointer at window point `p`, by the layout as it is, and whether its head stands at the end of its row.
    fn pointed(&self, p: Point<Pixels>) -> Option<(Selection, bool)> {
        let page = self.to_page(p);
        let spot = self.layout.hit_spot(page);
        let mouse = self.mouse_selection.as_ref()?;
        let sel = match mouse.unit {
            Granularity::Grapheme => Selection {
                anchor: self.editor.sel.anchor,
                head: spot.at,
            },
            g => spanning(mouse.origin.clone(), self.unit_at_point(page, spot, g)),
        };
        Some((sel, spot.end && sel.head == spot.at))
    }

    /// Put the selection's end under the pointer by the layout as it is; whether it moved.
    fn follow_pointer(&mut self, p: Point<Pixels>) -> bool {
        let Some((sel, end)) = self.pointed(p) else {
            return false;
        };
        let old = self.editor.sel;
        self.editor.set_selection(sel);
        self.affinity = end && self.editor.sel.head == sel.head;
        let moved = self.editor.sel != old;
        if let Some(mouse) = self.mouse_selection.as_mut().filter(|_| moved) {
            mouse.stale = true;
        }
        moved
    }

    /// Extend the selection to the pointer at window point `p`; the next frame works out what it reveals.
    fn select_to(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) {
        let moved = self.follow_pointer(p);
        self.update_links();
        Blink::pause(self, cx);
        if let Some(mouse) = self.mouse_selection.as_mut() {
            mouse.seen.clear();
        }
        if moved {
            cx.notify();
        }
    }

    /// The window point a drag holds the button at, if a drag holds it.
    fn dragging(&self) -> Option<Point<Pixels>> {
        let mouse = self.mouse_selection.as_ref().filter(|m| m.dragged)?;
        mouse.last
    }

    /// While a drag holds the button, put the selection's end under the pointer by the layout just made, and work out once what the selection reveals. Returns whether that changed, so the page is laid out again. When the reveals go round, the drag keeps all of them open and reveals nothing new until the button is released.
    pub(crate) fn settle_drag(&mut self) -> bool {
        let Some(p) = self.dragging() else {
            return false;
        };
        self.follow_pointer(p);
        let range = self.editor.sel.range();
        let Some(mouse) = self
            .mouse_selection
            .as_mut()
            .filter(|m| m.stale && !m.frozen)
        else {
            return false;
        };
        mouse.stale = false;
        let reveal = self.editor.note.reveal_in(range);
        let Some(mouse) = self.mouse_selection.as_mut() else {
            return false;
        };
        if reveal == mouse.reveal {
            return false;
        }
        let next = match mouse.seen.contains(&reveal) {
            true => {
                mouse.frozen = true;
                (mouse.seen.iter().flatten())
                    .chain(&reveal)
                    .chain(&mouse.reveal)
                    .copied()
                    .collect()
            }
            false => reveal,
        };
        mouse.seen.push(next.clone());
        mouse.reveal = next;
        true
    }

    /// After laying out what [`Self::settle_drag`] revealed: whether the pointer now lands elsewhere, so another frame settles again.
    pub(crate) fn drag_unsettled(&mut self) -> bool {
        self.dragging().is_some_and(|p| self.follow_pointer(p))
    }

    pub(crate) fn mouse_up(&mut self) {
        if let Some(mouse) = self.mouse_selection.as_mut() {
            mouse.last = None;
        }
        self.auto_scroll.stop();
    }

    /// How far the page is scrolled (for tests and tools).
    pub fn scroll_top(&self) -> Pixels {
        self.scroll
    }
}

impl AutoScrolls for TextPage {
    fn auto_scroll(&mut self) -> &mut AutoScroll {
        &mut self.auto_scroll
    }

    fn scroll_step(&mut self, delta: Pixels, at: Point<Pixels>, cx: &mut Context<Self>) {
        let max = (self.layout.height - self.bounds.size.height).max(gpui::px(0.));
        self.scroll = (self.scroll + delta).clamp(gpui::px(0.), max);
        self.select_to(at, cx);
        cx.notify();
    }
}
