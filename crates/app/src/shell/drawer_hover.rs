use super::drawer::Area;
use super::frame::Frame;
use gpui::{Context, Window, px};
use std::time::Duration;

const REST: Duration = Duration::from_millis(150);
const GRACE: Duration = Duration::from_millis(200);
const MARGIN: f32 = 8.;

impl Frame {
    pub(super) fn lock_drawer(&mut self) {
        self.drawer.hover = None;
    }

    pub(super) fn unlock_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.drawer.hover = None;
        if self.drawer_busy(cx) || !self.drawer_shown(window) || self.docks(window) {
            return;
        }
        if self.pointer_on_drawer(window) {
            self.drawer.stay = false;
        } else if !self.drawer.stay {
            if self.drawer.peeking {
                (self.drawer.open, self.drawer.peeking) = (false, false);
                self.focus_page(window, cx);
            }
            let tab = self.lit(cx);
            self.choose(&tab, window, cx);
        }
        cx.notify();
    }

    pub(super) fn hover_area(
        &mut self,
        opener: bool,
        over: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.drawer_busy(cx) {
            self.drawer.hover = None;
            return;
        }
        if over && (self.drawer_shown(window) || !opener) {
            (self.drawer.hover, self.drawer.stay) = (None, false);
            return;
        }
        if over && self.pinned_view(window) {
            return;
        }
        let wait = if over { REST } else { GRACE };
        self.drawer.hover = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update_in(cx, |f, window, cx| f.hover_settled(window, cx));
        }));
    }

    fn pointer_on(area: &Area, window: &Window) -> bool {
        let at = window.mouse_position();
        area.get()
            .is_some_and(|b| b.dilate(px(MARGIN)).contains(&at))
    }

    fn pointer_on_drawer(&self, window: &Window) -> bool {
        let on_opener = Self::pointer_on(&self.drawer.spine, window)
            || Self::pointer_on(&self.drawer.button, window);
        let on_drawer = self.drawer_shown(window) && Self::pointer_on(&self.drawer.area, window);
        on_opener || on_drawer
    }

    fn hover_settled(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.drawer_busy(cx) {
            return;
        }
        let on_opener = Self::pointer_on(&self.drawer.spine, window)
            || Self::pointer_on(&self.drawer.button, window);
        let shown = self.drawer_shown(window);
        let on_drawer = shown && Self::pointer_on(&self.drawer.area, window);
        if on_opener && !shown && !self.pinned_view(window) {
            let tab = self.lit(cx);
            self.choose(&tab, window, cx);
            (self.drawer.open, self.drawer.peeking) = (true, true);
        } else if on_opener || on_drawer {
            self.drawer.stay = false;
        } else if !self.drawer.stay {
            if self.drawer.peeking {
                (self.drawer.open, self.drawer.peeking) = (false, false);
            }
            let tab = self.lit(cx);
            self.choose(&tab, window, cx);
        }
        cx.notify();
    }
}
