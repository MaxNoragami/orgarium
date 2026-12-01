//! The button held down on the days: where it went down, and whether the
//! pointer has gone far enough to drag. While the button is down, the
//! calendar follows the pointer anywhere in the window, so a release off
//! the days or a move with the button already up is never missed. The
//! owner hears of a window going inactive itself.
use super::grid::day_at;
use super::state::CalendarEvent;
use chrono::NaiveDate;
use gpui::{
    App, Bounds, DispatchPhase, Entity, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    Window,
};
use std::rc::Rc;

/// How far the pointer moves from the press before the press is a drag.
pub const SLOP: f32 = 4.;

/// A press on a day.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Press {
    /// Where the button went down.
    pub at: Point<Pixels>,
    /// Whether the pointer has gone [`SLOP`] away: the press is a drag.
    pub moved: bool,
    /// The last day the drag was on.
    pub over: Option<NaiveDate>,
}

impl Press {
    pub fn new(at: Point<Pixels>) -> Self {
        Self {
            at,
            moved: false,
            over: None,
        }
    }
}

pub type Held = Entity<Option<Press>>;
type Handler = Rc<dyn Fn(&CalendarEvent, &mut Window, &mut App)>;

/// Listen, for the frame, to the whole window: while `held` has a press,
/// send a drag as the pointer moves over days past the slop, the release
/// with the day under it (none off the days), and a cancel for a move with the button up. The listeners stand in every frame, so a release in the same
/// frame as its press still comes.
pub fn follow(
    held: Held,
    bounds: Bounds<Pixels>,
    weeks: Rc<Vec<[NaiveDate; 7]>>,
    send: Handler,
    window: &mut Window,
) {
    let (h, f, w) = (held.clone(), send.clone(), weeks.clone());
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
        let Some(p) = *h.read(cx) else { return };
        if phase != DispatchPhase::Bubble {
            return;
        }
        if e.pressed_button != Some(MouseButton::Left) {
            h.update(cx, |h, _| *h = None);
            return f(&CalendarEvent::Cancel, window, cx);
        }
        let (dx, dy) = (e.position.x - p.at.x, e.position.y - p.at.y);
        let far = f32::from(dx).hypot(f32::from(dy)) >= SLOP;
        if !p.moved && !far {
            return;
        }
        let day = day_at(bounds, &w, e.position).filter(|d| p.over != Some(*d));
        let now = Press {
            moved: true,
            over: day.or(p.over),
            ..p
        };
        h.update(cx, |h, _| *h = Some(now));
        if let Some(d) = day {
            f(&CalendarEvent::Drag(d), window, cx);
        }
    });
    window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
        if held.read(cx).is_none() {
            return;
        }
        if phase != DispatchPhase::Bubble || e.button != MouseButton::Left {
            return;
        }
        held.update(cx, |h, _| *h = None);
        let at = day_at(bounds, &weeks, e.position);
        send(&CalendarEvent::Release(at), window, cx);
    });
}
