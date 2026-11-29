//! Scrolling while a drag holds the pointer near or past the top or
//! bottom edge, derived from GPUI Kit's `AutoScroll` (see NOTICE).
use gpui::{Bounds, Context, Pixels, Point, Task, px};
use std::time::Duration;

const MIN_SPEED: f32 = 12.;
const MAX_SPEED: f32 = 64.;
/// Scrolling starts this far inside the edge, so it works full screen.
const INNER_ZONE: f32 = 16.;
/// Distance past the trigger to reach full speed.
const OUTER_RAMP: f32 = 80.;

/// Where a view keeps its auto-scroll, and what one step does.
pub trait AutoScrolls: Sized + 'static {
    fn auto_scroll(&mut self) -> &mut AutoScroll;
    /// Scroll by `delta` (positive is down) and extend the selection to
    /// the pointer at `at`.
    fn scroll_step(&mut self, delta: Pixels, at: Point<Pixels>, cx: &mut Context<Self>);
}

#[derive(Default)]
pub struct AutoScroll {
    delta: Option<Pixels>,
    at: Option<Point<Pixels>>,
    task: Option<Task<()>>,
}

impl AutoScroll {
    /// The scroll per frame for a pointer at `y` over `bounds`.
    pub fn delta_for(y: Pixels, bounds: Bounds<Pixels>) -> Option<Pixels> {
        let bottom = bounds.bottom() - px(INNER_ZONE);
        let top = bounds.top() + px(INNER_ZONE);
        let speed = |past: Pixels| {
            let t = (past / px(INNER_ZONE + OUTER_RAMP)).min(1.);
            px(MIN_SPEED + t * (MAX_SPEED - MIN_SPEED))
        };
        if y > bottom {
            Some(speed(y - bottom))
        } else if y < top {
            Some(-speed(top - y))
        } else {
            None
        }
    }

    /// Follow the pointer at `at`: scroll each frame while it is near an edge.
    pub fn follow<V: AutoScrolls>(
        view: &mut V,
        at: Point<Pixels>,
        bounds: Bounds<Pixels>,
        cx: &mut Context<V>,
    ) {
        let s = view.auto_scroll();
        s.delta = Self::delta_for(at.y, bounds);
        s.at = Some(at);
        if s.delta.is_none() {
            s.task = None;
        } else if s.task.is_none() {
            s.task = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(16))
                        .await;
                    let alive = this.update(cx, |v, cx| {
                        let s = v.auto_scroll();
                        let (Some(delta), Some(at)) = (s.delta, s.at) else {
                            return false;
                        };
                        v.scroll_step(delta, at, cx);
                        true
                    });
                    if !alive.unwrap_or(false) {
                        break;
                    }
                }
            }));
        }
    }

    pub fn stop(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    #[test]
    fn a_dead_zone_and_even_ramps_at_both_edges() {
        let bounds = Bounds::new(point(px(0.), px(100.)), size(px(200.), px(100.)));
        assert_eq!(AutoScroll::delta_for(px(150.), bounds), None);
        let top = AutoScroll::delta_for(px(80.), bounds).unwrap();
        let bottom = AutoScroll::delta_for(px(220.), bounds).unwrap();
        assert_eq!(top, -bottom);
        assert!(top < px(-12.));
    }
}
