//! Derived from GPUI Kit's `AutoScroll` (see NOTICE).
use gpui::{Bounds, Context, Pixels, Point, Task, px};
use std::time::Duration;

const MIN_SPEED: f32 = 12.;
const MAX_SPEED: f32 = 64.;
const INNER_ZONE: f32 = 16.;
const OUTER_RAMP: f32 = 80.;
// A drag this far past an edge still scrolls; further off, it is headed elsewhere.
const EDGE: f32 = 48.;

pub trait AutoScrolls: Sized + 'static {
    fn auto_scroll(&mut self) -> &mut AutoScroll;
    fn scroll_step(&mut self, delta: Pixels, at: Point<Pixels>, cx: &mut Context<Self>);
}

#[derive(Default)]
pub struct AutoScroll {
    delta: Option<Pixels>,
    at: Option<Point<Pixels>>,
    task: Option<Task<()>>,
}

impl AutoScroll {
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

    pub fn delta_near(at: Point<Pixels>, bounds: Bounds<Pixels>) -> Option<Pixels> {
        let across = at.x >= bounds.left() && at.x <= bounds.right();
        let near = at.y >= bounds.top() - px(EDGE) && at.y <= bounds.bottom() + px(EDGE);
        (across && near).then(|| Self::delta_for(at.y, bounds))?
    }

    pub fn follow<V: AutoScrolls>(
        view: &mut V,
        at: Point<Pixels>,
        delta: Option<Pixels>,
        cx: &mut Context<V>,
    ) {
        let s = view.auto_scroll();
        s.delta = delta;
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

    pub fn is_active(&self) -> bool {
        self.delta.is_some()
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
