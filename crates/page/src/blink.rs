//! The caret's blink, derived from GPUI Kit's `BlinkCursor` (see NOTICE):
//! it blinks every half second, and shows steadily while keys or the
//! mouse are busy, resuming a moment after they stop.
use gpui::{Context, Task};
use std::time::Duration;

const INTERVAL: Duration = Duration::from_millis(500);
const PAUSE_DELAY: Duration = Duration::from_millis(300);

/// Where a view keeps its blink.
pub trait Blinks: Sized + 'static {
    fn blink(&mut self) -> &mut Blink;
}

pub struct Blink {
    visible: bool,
    paused: bool,
    epoch: usize,
    task: Task<()>,
}

impl Default for Blink {
    fn default() -> Self {
        Self {
            visible: true,
            paused: false,
            epoch: 0,
            task: Task::ready(()),
        }
    }
}

impl Blink {
    pub fn visible(&self) -> bool {
        self.paused || self.visible
    }

    fn next_epoch(&mut self) -> usize {
        self.epoch += 1;
        self.epoch
    }

    /// Show the caret now and restart the delay before it blinks again.
    pub fn pause<V: Blinks>(view: &mut V, cx: &mut Context<V>) {
        let b = view.blink();
        b.paused = true;
        b.visible = true;
        let epoch = b.next_epoch();
        b.task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE_DELAY).await;
            let _ = this.update(cx, |v, cx| {
                v.blink().paused = false;
                Self::tick(v, epoch, cx);
            });
        });
    }

    fn tick<V: Blinks>(view: &mut V, epoch: usize, cx: &mut Context<V>) {
        let b = view.blink();
        if b.paused || epoch != b.epoch {
            b.visible = true;
            return;
        }
        b.visible = !b.visible;
        let epoch = b.next_epoch();
        b.task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(INTERVAL).await;
            let _ = this.update(cx, |v, cx| Self::tick(v, epoch, cx));
        });
        cx.notify();
    }
}
