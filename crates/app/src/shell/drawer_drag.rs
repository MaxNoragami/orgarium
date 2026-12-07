//! Dragging the drawer's edge, floating or docked. It follows the pointer between its least width and the page's
//! room. Past the page's room, letting go opens the notebook's page; docked, toward the spine past a point, letting
//! go unpins it, and it floats. While the pointer is past such a point the drawer says what letting go does; back
//! out of it, it says nothing. Letting go anywhere else keeps the width.
use super::frame::Frame;
use super::spine;
use super::ui_state;
use gpui::{Context, Pixels, Window};

/// How much room a drawer leaves the page: widened past it, letting go opens the notebook's page.
pub(super) const PAGE_ROOM: f32 = 360.;
/// The least a drawer is wide, and how near the spine a docked drawer's edge goes before letting go unpins it.
pub(super) const MIN: f32 = 220.;
const UNPIN_AT: f32 = 150.;

/// What letting go of the edge does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Zone {
    /// Opens the notebook's page.
    Page,
    /// Unpins the drawer, and it floats.
    Unpin,
}

/// The drawer's edge being dragged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Drag {
    pub docked: bool,
    /// Its width when the drag began, which it keeps when letting go opens the page or unpins.
    pub from: f32,
    /// What letting go does now, if anything beyond keeping the width.
    pub zone: Option<Zone>,
}

impl Frame {
    /// The widest a drawer is before letting go opens the notebook's page.
    fn page_at(window: &Window) -> f32 {
        let room = f32::from(window.viewport_size().width) - spine::WIDTH - PAGE_ROOM;
        room.max(MIN)
    }

    /// The drawer's width now: docked or floating.
    pub(super) fn drawer_width(&self, window: &Window) -> f32 {
        match self.docks(window) {
            true => self.drawer.width,
            false => self.drawer.float_width,
        }
    }

    /// The drawer's edge dragged to `x` across the window.
    pub(super) fn drag_edge(&mut self, x: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        let docked = self.docks(window);
        let from = self
            .drawer
            .drag
            .map_or(self.drawer_width(window), |d| d.from);
        let wide = f32::from(x) - spine::WIDTH;
        let page_at = Self::page_at(window);
        let zone = match () {
            _ if wide > page_at => Some(Zone::Page),
            _ if docked && wide < UNPIN_AT => Some(Zone::Unpin),
            _ => None,
        };
        let width = wide.clamp(MIN, page_at);
        match docked {
            true => self.drawer.width = width,
            false => self.drawer.float_width = width,
        }
        self.drawer.drag = Some(Drag { docked, from, zone });
        self.lock_drawer();
        cx.notify();
    }

    /// The drawer's edge let go: it opens the page, unpins, or keeps its width, and the drawer looks again where the
    /// pointer is.
    pub(super) fn let_edge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.drawer.drag.take() else {
            return;
        };
        let width = match drag.docked {
            true => &mut self.drawer.width,
            false => &mut self.drawer.float_width,
        };
        if drag.zone.is_some() {
            *width = drag.from;
        }
        match drag.zone {
            Some(Zone::Page) => {
                let book = self.drawer.chosen.clone();
                self.show_page(book, window, cx);
            }
            Some(Zone::Unpin) => {
                self.set_pinned(false, window, cx);
                let d = &mut self.drawer;
                (d.open, d.peeking, d.stay) = (true, true, true);
            }
            None => {
                let (docked, width) = (self.drawer.width, self.drawer.float_width);
                ui_state::update(|s| (s.width, s.float_width) = (docked, width), cx);
            }
        }
        self.unlock_drawer(window, cx);
        cx.notify();
    }
}
