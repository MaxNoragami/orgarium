use super::frame::Frame;
use super::spine;
use super::ui_state;
use gpui::{Context, Pixels, Window};

pub(super) const PAGE_ROOM: f32 = 360.;
pub(super) const MIN: f32 = 220.;
const UNPIN_AT: f32 = 150.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Zone {
    Page,
    Unpin,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Drag {
    pub docked: bool,
    pub from: f32,
    pub zone: Option<Zone>,
}

impl Frame {
    fn page_at(window: &Window) -> f32 {
        let room = f32::from(window.viewport_size().width) - spine::WIDTH - PAGE_ROOM;
        room.max(MIN)
    }

    pub(super) fn drawer_width(&self, window: &Window) -> f32 {
        match self.docks(window) {
            true => self.drawer.width,
            false => self.drawer.float_width,
        }
    }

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
                let book = self.drawer.shows().clone();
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
