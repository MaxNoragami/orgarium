//! The drawer under the pointer. Resting on an opener, the spine or the sidebar button, the pointer opens the drawer
//! over the page; once it has been away from the openers and the drawer, past a small margin, for a short while,
//! the drawer goes. Opening a popover (row or tab menu), typing a name in place, or dragging the drawer's edge locks
//! the drawer in place without timers; once it closes, the drawer unlocks and closes right away if the pointer is away.
//! Pinned, with the notebook's view shown, the pointer opens nothing.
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
    /// Hold the floating drawer in place while a popover, in-place rename, or edge drag is active.
    pub(super) fn lock_drawer(&mut self) {
        self.drawer.hover = None;
    }

    /// Release the lock after a popover, in-place rename, or edge drag finishes: stay locked if another is still open,
    /// else close the floating drawer right away when the pointer is away from it and its openers.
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
            let book = self.context_book(cx);
            self.choose(&book, window, cx);
        }
        cx.notify();
    }

    /// The pointer came onto an opener (the spine or the sidebar button) or the drawer, or left one.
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

    /// Whether the pointer is on `area`, or within the margin around it.
    fn pointer_on(area: &Area, window: &Window) -> bool {
        let at = window.mouse_position();
        area.get()
            .is_some_and(|b| b.dilate(px(MARGIN)).contains(&at))
    }

    /// Whether the pointer is on an opener or on the shown drawer.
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
            let book = self.context_book(cx);
            self.choose(&book, window, cx);
            (self.drawer.open, self.drawer.peeking) = (true, true);
        } else if on_opener || on_drawer {
            self.drawer.stay = false;
        } else if !self.drawer.stay {
            if self.drawer.peeking {
                (self.drawer.open, self.drawer.peeking) = (false, false);
            }
            let book = self.context_book(cx);
            self.choose(&book, window, cx);
        }
        cx.notify();
    }
}
