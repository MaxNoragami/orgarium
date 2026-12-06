//! The drawer under the pointer. Resting on an opener, the spine or the sidebar button, the pointer opens the drawer
//! over the page; once it has been away from the openers and the drawer, past a small margin, for a short while,
//! the drawer goes. Nothing moves while the drawer's edge is dragged, or while a row's menu or a name typed in place
//! is open; the drawer looks again once they are done. Pinned, with the notebook's view shown, the pointer opens
//! nothing.
use super::drawer::Area;
use super::frame::Frame;
use gpui::{Context, Window, px};
use std::time::Duration;

/// How long the pointer rests on an opener before the drawer opens, and how long it is away before the drawer goes.
const REST: Duration = Duration::from_millis(150);
const GRACE: Duration = Duration::from_millis(200);
/// How far past the spine and the drawer the pointer still counts as on them.
const MARGIN: f32 = 8.;

impl Frame {
    /// The pointer came onto an opener (the spine or the sidebar button) or the drawer, or left one.
    pub(super) fn hover_area(
        &mut self,
        opener: bool,
        over: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.drawer.drag.is_some() {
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

    /// Look again where the pointer is, a short while from now: after a menu closed or a drag ended.
    pub(super) fn look_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hover_area(false, false, window, cx);
    }

    /// Whether the pointer is on `area`, or within the margin around it.
    fn pointer_on(area: &Area, window: &Window) -> bool {
        let at = window.mouse_position();
        area.get()
            .is_some_and(|b| b.dilate(px(MARGIN)).contains(&at))
    }

    fn hover_settled(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.drawer.drag.is_some() {
            return;
        }
        let on_opener = Self::pointer_on(&self.drawer.spine, window)
            || Self::pointer_on(&self.drawer.button, window);
        let shown = self.drawer_shown(window);
        let on_drawer = shown && Self::pointer_on(&self.drawer.area, window);
        if on_opener && !shown && !self.pinned_view(window) {
            let book = self.context_book(cx);
            self.choose(&book, window, cx);
            (self.drawer.open, self.drawer.peeking) = (true, true);
        } else if on_opener || on_drawer {
            self.drawer.stay = false;
        } else if !self.drawer.stay {
            if self.drawer_busy(cx) {
                return self.look_again(window, cx);
            }
            if self.drawer.peeking {
                (self.drawer.open, self.drawer.peeking) = (false, false);
            }
            let book = self.context_book(cx);
            self.choose(&book, window, cx);
        }
        cx.notify();
    }
}
