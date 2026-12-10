use super::drawer::Area;
use super::frame::Frame;
use gpui::{Context, Window, px};
use runtime::spine::Key;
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
        if self.drawer.hovered.is_some() {
            self.drawer.stay = false;
            return;
        }
        if over && (self.drawer_shown(window) || !opener) {
            (self.drawer.hover, self.drawer.stay) = (None, false);
            return;
        }
        if over && self.pinned_view(window) {
            return;
        }
        self.settle_after(if over { REST } else { GRACE }, window, cx);
    }

    pub(super) fn hover_tab(
        &mut self,
        tab: Key,
        over: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match over {
            true => self.drawer.hovered = Some(tab),
            false if self.drawer.hovered.as_ref() == Some(&tab) => self.drawer.hovered = None,
            false => return,
        }
        if !self.drawer_busy(cx) && !self.docks(window) && !self.on_page() {
            self.settle_after(if over { REST } else { GRACE }, window, cx);
        }
        cx.notify();
    }

    fn settle_after(&mut self, wait: Duration, window: &mut Window, cx: &mut Context<Self>) {
        self.drawer.hover = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update_in(cx, |f, window, cx| f.hover_settled(window, cx));
        }));
    }

    fn pointer_on(area: &Area, margin: f32, window: &Window) -> bool {
        let at = window.mouse_position();
        area.get()
            .is_some_and(|b| b.dilate(px(margin)).contains(&at))
    }

    fn pointer_near(&self, margin: f32, window: &Window) -> (bool, bool) {
        let on_opener = Self::pointer_on(&self.drawer.spine, margin, window)
            || Self::pointer_on(&self.drawer.button, margin, window);
        let shown = self.drawer_shown(window);
        (
            on_opener,
            shown && Self::pointer_on(&self.drawer.area, margin, window),
        )
    }

    fn pointer_on_drawer(&self, window: &Window) -> bool {
        let (on_opener, on_drawer) = self.pointer_near(MARGIN, window);
        on_opener || on_drawer
    }

    fn hover_settled(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.drawer_busy(cx) {
            return;
        }
        let (on_opener, on_drawer) = self.pointer_near(MARGIN, window);
        let shown = self.drawer_shown(window);
        let rested = self.drawer.hovered.clone().filter(|_| on_opener);
        if on_opener && !shown && !self.pinned_view(window) {
            let tab = rested.unwrap_or_else(|| self.lit(cx));
            self.choose(&tab, window, cx);
            (self.drawer.open, self.drawer.peeking) = (true, true);
        } else if on_opener || on_drawer {
            self.drawer.stay = false;
            let moved = rested.filter(|t| shown && *t != self.drawer.chosen && !self.docks(window));
            if let Some(tab) = moved {
                self.choose(&tab, window, cx);
            }
            let (opener, drawer) = self.pointer_near(0., window);
            if !opener && !drawer {
                self.settle_after(GRACE, window, cx);
            }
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
