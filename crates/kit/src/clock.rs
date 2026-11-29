//! A clock-face time picker: pick the hour on a dial (1–12 outside,
//! 13–00 inside), then the minute; or type digits, or use the arrows.
use crate::{CONTEXT, Palette};
use chrono::{NaiveTime, Timelike};
use gpui::{
    Animation, AnimationExt, App, Bounds, Context, Div, ElementId, Entity, EventEmitter,
    FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, PathBuilder, Pixels, Point, RenderOnce, Role,
    Stateful, StatefulInteractiveElement, Styled, Window, canvas, div, ease_out_quint, point,
    prelude::FluentBuilder, px,
};
use std::{cell::Cell, f32::consts::PI, rc::Rc};

const DIAL: f32 = 232.;
const OUTER: f32 = 92.;
const INNER: f32 = 62.;
const LABEL: f32 = 32.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Hour,
    Minute,
}

pub enum ClockEvent {
    /// The time changed (dial, arrows or digits).
    Changed(NaiveTime),
    /// Enter on the minutes.
    Done(NaiveTime),
}

pub struct ClockState {
    pub focus_handle: FocusHandle,
    hour: u32,
    minute: u32,
    mode: Mode,
    /// Digits typed so far in the current field.
    typed: String,
    dial: Rc<Cell<Bounds<Pixels>>>,
    dragging: bool,
    /// Has a time been chosen? Until then the shown time is only a
    /// suggestion, drawn in grey.
    chosen: bool,
    /// Times that can be picked, inclusive (an end after its start).
    limits: (Option<NaiveTime>, Option<NaiveTime>),
}

impl EventEmitter<ClockEvent> for ClockState {}

impl ClockState {
    pub fn new(time: NaiveTime, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            hour: time.hour(),
            minute: time.minute(),
            mode: Mode::Hour,
            typed: String::new(),
            dial: Rc::default(),
            dragging: false,
            chosen: true,
            limits: (None, None),
        }
    }

    pub fn time(&self) -> NaiveTime {
        NaiveTime::from_hms_opt(self.hour, self.minute, 0).unwrap_or_default()
    }
    /// Show `time`, without emitting.
    pub fn set_time(&mut self, time: NaiveTime, cx: &mut Context<Self>) {
        (self.hour, self.minute) = (time.hour(), time.minute());
        self.typed.clear();
        self.chosen = true;
        cx.notify();
    }

    /// Suggest `time` without choosing it: shown in grey until changed.
    pub fn suggest(&mut self, time: NaiveTime, cx: &mut Context<Self>) {
        self.set_time(time, cx);
        self.chosen = false;
    }

    pub fn is_chosen(&self) -> bool {
        self.chosen
    }
    pub fn mode(&self) -> Mode {
        self.mode
    }
    pub fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.mode = mode;
        self.typed.clear();
        cx.notify();
    }

    /// Only times from `min` to `max` can be picked; others show disabled.
    pub fn set_limits(&mut self, min: Option<NaiveTime>, max: Option<NaiveTime>) {
        self.limits = (min, max);
    }

    /// Can `hour`, or `hour:minute`, be picked?
    pub fn allows(&self, hour: u32, minute: Option<u32>) -> bool {
        let (lo, hi) = self.limits;
        let at = |m: u32| NaiveTime::from_hms_opt(hour, m, 0).unwrap_or_default();
        let (first, last) = match minute {
            Some(m) => (at(m), at(m)),
            None => (at(0), at(59)),
        };
        lo.is_none_or(|lo| last >= lo) && hi.is_none_or(|hi| first <= hi)
    }

    /// The nearest time to `t` inside the limits.
    fn within(&self, mut t: NaiveTime) -> NaiveTime {
        if let Some(lo) = self.limits.0 {
            t = t.max(lo);
        }
        if let Some(hi) = self.limits.1 {
            t = t.min(hi);
        }
        t
    }

    fn set(&mut self, hour: u32, minute: u32, cx: &mut Context<Self>) {
        let t = NaiveTime::from_hms_opt(hour % 24, minute % 60, 0).unwrap_or_default();
        let t = self.within(t);
        let (hour, minute) = (t.hour(), t.minute());
        (self.hour, self.minute) = (hour, minute);
        self.chosen = true;
        cx.emit(ClockEvent::Changed(self.time()));
        cx.notify();
    }

    /// Step the field in focus by `by`.
    pub fn step(&mut self, by: i32, cx: &mut Context<Self>) {
        self.typed.clear();
        match self.mode {
            Mode::Hour => self.set(
                (self.hour as i32 + by).rem_euclid(24) as u32,
                self.minute,
                cx,
            ),
            Mode::Minute => self.set(
                self.hour,
                (self.minute as i32 + by).rem_euclid(60) as u32,
                cx,
            ),
        }
    }

    /// Enter: from the hour go on to the minutes; on the minutes, done.
    pub fn confirm(&mut self, cx: &mut Context<Self>) {
        match self.mode {
            Mode::Hour => self.set_mode(Mode::Minute, cx),
            Mode::Minute => {
                let t = self.within(self.time());
                if t != self.time() || !self.chosen {
                    self.set(t.hour(), t.minute(), cx);
                }
                cx.emit(ClockEvent::Done(t));
            }
        }
    }

    /// A typed digit: two make an hour (or one above 2), then the minutes.
    pub fn digit(&mut self, d: u32, cx: &mut Context<Self>) {
        self.typed.push(char::from_digit(d, 10).unwrap_or('0'));
        let n: u32 = self.typed.parse().unwrap_or(0);
        match self.mode {
            Mode::Hour => {
                self.set(n.min(23), self.minute, cx);
                if self.typed.len() == 2 || n > 2 {
                    self.set_mode(Mode::Minute, cx);
                }
            }
            Mode::Minute => {
                if self.typed.len() == 1 {
                    self.set(self.hour, n * 10, cx);
                } else {
                    self.set(self.hour, n.min(59), cx);
                    self.typed.clear();
                }
            }
        }
    }

    /// The dial let go: an hour picked moves on to the minutes; a minute
    /// stays until Done, so the choice can be checked first.
    fn release(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.dragging) && self.mode == Mode::Hour {
            self.set_mode(Mode::Minute, cx);
        }
    }

    /// The value under `p` on the dial, for the current mode.
    fn pick_at(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) {
        let b = self.dial.get();
        let c = b.center();
        let (dx, dy) = (f32::from(p.x - c.x), f32::from(p.y - c.y));
        let angle = dx.atan2(-dy).rem_euclid(2. * PI);
        let r = (dx * dx + dy * dy).sqrt();
        match self.mode {
            Mode::Hour => {
                let k = ((angle / (PI / 6.)).round() as u32) % 12;
                let inner = r < (OUTER + INNER) / 2.;
                let hour = match (inner, k) {
                    (false, 0) => 12,
                    (false, k) => k,
                    (true, 0) => 0,
                    (true, k) => k + 12,
                };
                self.set(hour, self.minute, cx);
            }
            Mode::Minute => {
                let m = ((angle / (PI / 30.)).round() as u32) % 60;
                self.set(self.hour, m, cx);
            }
        }
    }
}

fn hour_label(h: u32) -> String {
    if h == 0 { "00".into() } else { h.to_string() }
}

/// Where minute `m` (or hour `m / 5`) sits at radius `r` from the centre.
fn spot(m: u32, r: f32) -> (f32, f32) {
    let a = m as f32 * PI / 30.;
    (DIAL / 2. + r * a.sin(), DIAL / 2. - r * a.cos())
}

#[derive(IntoElement)]
pub struct Clock {
    id: ElementId,
    state: Entity<ClockState>,
    palette: Palette,
    motion: crate::Motion,
}

impl Clock {
    pub fn new(id: impl Into<ElementId>, state: &Entity<ClockState>, palette: Palette) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            palette,
            motion: crate::Motion::default(),
        }
    }

    pub fn motion(mut self, motion: crate::Motion) -> Self {
        self.motion = motion;
        self
    }

    /// The hour or minute in the header; pressing it picks that field.
    fn field(&self, mode: Mode, text: String, s: &ClockState) -> Stateful<Div> {
        let p = &self.palette;
        let state = self.state.clone();
        let on = s.mode == mode;
        let name = if mode == Mode::Hour { "Hour" } else { "Minute" };
        div()
            .id(name)
            .child(crate::probe(name))
            .role(Role::SpinButton)
            .aria_label(format!("{name} {text}"))
            .px_2()
            .rounded(px(8.))
            .cursor_pointer()
            .text_size(px(40.))
            .text_color(match (s.chosen, on) {
                (false, _) => p.faint,
                (true, true) => p.accent,
                (true, false) => p.ink,
            })
            .when(on && s.chosen, |d| d.bg(p.range))
            .when(on && !s.chosen, |d| d.bg(p.hover))
            .child(text)
            .on_click(move |_, _, cx| state.update(cx, |s, cx| s.set_mode(mode, cx)))
    }

    fn dial(&self, s: &ClockState) -> Stateful<Div> {
        let p = self.palette;
        // The selected spot: which label and at what radius.
        let (k, r) = match s.mode {
            Mode::Hour => match s.hour {
                0 => (0, INNER),
                12 => (0, OUTER),
                h if h > 12 => (h - 12, INNER),
                h => (h, OUTER),
            },
            Mode::Minute => (s.minute, OUTER),
        };
        let labels: Vec<(String, u32, f32)> = match s.mode {
            Mode::Hour => (0..12)
                .map(|k| (if k == 0 { 12 } else { k }, k, OUTER))
                .chain((0..12).map(|k| (if k == 0 { 0 } else { k + 12 }, k, INNER)))
                .filter(|&(h, _, _)| h != s.hour)
                .map(|(h, k, r)| (hour_label(h), k * 5, r))
                .collect(),
            Mode::Minute => (0..12)
                .filter(|&k| k * 5 != s.minute)
                .map(|k| (format!("{:02}", k * 5), k * 5, OUTER))
                .collect(),
        };
        // The picked value sits in a filled circle on its own spot, so
        // nothing is drawn over the other numbers.
        let (picked, at) = match s.mode {
            Mode::Hour => (hour_label(s.hour), spot(k * 5, r)),
            Mode::Minute => (format!("{:02}", s.minute), spot(s.minute, OUTER)),
        };
        let bounds = s.dial.clone();
        // The hand: from the centre to the edge of the picked circle, under
        // the numbers.
        let ink = if s.chosen { p.accent } else { p.muted };
        let probe = canvas(
            move |b, _, _| bounds.set(b),
            move |b, _, window, _| {
                let c = b.center();
                let (dx, dy) = (at.0 - DIAL / 2., at.1 - DIAL / 2.);
                let len = dx.hypot(dy);
                let k = (len - LABEL / 2.) / len;
                let end = point(c.x + px(dx * k), c.y + px(dy * k));
                let mut path = PathBuilder::stroke(px(1.5));
                path.move_to(c);
                path.line_to(end);
                if let Ok(path) = path.build() {
                    window.paint_path(path, ink);
                }
                let dot = Bounds::new(
                    point(c.x - px(3.), c.y - px(3.)),
                    gpui::size(px(6.), px(6.)),
                );
                window.paint_quad(gpui::fill(dot, ink).corner_radii(px(3.)));
            },
        )
        .absolute()
        .size_full();
        let label = |text: String, (x, y): (f32, f32), size: f32| {
            div()
                .absolute()
                .left(px(x - LABEL / 2.))
                .top(px(y - LABEL / 2.))
                .size(px(LABEL))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(size))
                .line_height(px(LABEL))
                .child(text)
        };
        let small = |r: f32| if r == INNER { 12. } else { 14. };
        // Numbers the picked circle would cover give way to it.
        let clear = |(x, y): (f32, f32)| (x - at.0).hypot(y - at.1) >= LABEL * 0.9;
        let face = div()
            .absolute()
            .size_full()
            .children(
                labels
                    .into_iter()
                    .filter(|(_, k, r)| clear(spot(*k, *r)))
                    .map(|(text, k, r)| {
                        let n: u32 = text.parse().unwrap_or(0);
                        let allowed = match s.mode {
                            Mode::Hour => s.allows(n, None),
                            Mode::Minute => s.allows(s.hour, Some(n)),
                        };
                        let color = if !allowed {
                            p.faint
                        } else if r == INNER {
                            p.muted
                        } else {
                            p.ink
                        };
                        label(text, spot(k, r), small(r)).text_color(color)
                    }),
            )
            .child(
                label(picked, at, small(r))
                    .rounded_full()
                    .bg(ink)
                    .text_color(p.on_accent),
            );
        let face = match self.motion.step {
            Some(d) => face
                .with_animation(
                    ("dial-face", s.mode as usize),
                    Animation::new(d).with_easing(ease_out_quint()),
                    |d, t| d.opacity(0.4 + 0.6 * t),
                )
                .into_any_element(),
            None => face.into_any_element(),
        };
        let down = self.state.clone();
        let moved = self.state.clone();
        let up = self.state.clone();
        let out = self.state.clone();
        div()
            .id("dial")
            .child(crate::probe("dial"))
            .role(Role::Slider)
            .aria_label(if s.mode == Mode::Hour {
                "Hour dial"
            } else {
                "Minute dial"
            })
            .relative()
            .size(px(DIAL))
            .rounded_full()
            .bg(p.hover)
            .cursor_pointer()
            .child(probe)
            .child(face)
            .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, _, cx| {
                down.update(cx, |s, cx| {
                    s.dragging = true;
                    s.typed.clear();
                    s.pick_at(e.position, cx);
                })
            })
            .on_mouse_move(move |e: &MouseMoveEvent, _, cx| {
                moved.update(cx, |s, cx| {
                    if s.dragging && e.pressed_button == Some(MouseButton::Left) {
                        s.pick_at(e.position, cx);
                    }
                })
            })
            .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, _, cx| {
                up.update(cx, |s, cx| s.release(cx))
            })
            .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, _, cx| {
                out.update(cx, |s, cx| s.release(cx))
            })
    }
}

impl RenderOnce for Clock {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let s = self.state.read(cx);
        let p = self.palette;
        let header = div()
            .flex()
            .items_center()
            .justify_center()
            .gap_1()
            .child(self.field(Mode::Hour, format!("{:02}", s.hour), s))
            .child(div().text_size(px(40.)).text_color(p.muted).child(":"))
            .child(self.field(Mode::Minute, format!("{:02}", s.minute), s));
        let dial = self.dial(s);
        let focus = s.focus_handle.clone();
        let (up, down, left, right, pick, keys) = (
            self.state.clone(),
            self.state.clone(),
            self.state.clone(),
            self.state.clone(),
            self.state.clone(),
            self.state.clone(),
        );
        div()
            .id(self.id)
            .key_context(CONTEXT)
            .track_focus(&focus)
            .role(Role::Group)
            .aria_label("Time")
            .w(px(266.))
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .font_family(p.font)
            .text_color(p.ink)
            .child(header)
            .child(dial)
            .on_action(move |_: &crate::Up, _, cx| up.update(cx, |s, cx| s.step(1, cx)))
            .on_action(move |_: &crate::Down, _, cx| down.update(cx, |s, cx| s.step(-1, cx)))
            .on_action(move |_: &crate::Left, _, cx| {
                left.update(cx, |s, cx| s.set_mode(Mode::Hour, cx))
            })
            .on_action(move |_: &crate::Right, _, cx| {
                right.update(cx, |s, cx| s.set_mode(Mode::Minute, cx))
            })
            .on_action(move |_: &crate::Pick, _, cx| pick.update(cx, |s, cx| s.confirm(cx)))
            .on_key_down(move |e: &KeyDownEvent, _, cx| {
                let k = &e.keystroke;
                if k.modifiers.modified() {
                    return;
                }
                if let Some(d) = k.key.chars().next().and_then(|c| c.to_digit(10))
                    && k.key.len() == 1
                {
                    keys.update(cx, |s, cx| s.digit(d, cx));
                    cx.stop_propagation();
                }
            })
    }
}
