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
use std::{cell::Cell, f32::consts::PI, rc::Rc, time::Duration};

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
        }
    }

    pub fn time(&self) -> NaiveTime {
        NaiveTime::from_hms_opt(self.hour, self.minute, 0).unwrap_or_default()
    }
    /// Show `time`, without emitting.
    pub fn set_time(&mut self, time: NaiveTime, cx: &mut Context<Self>) {
        (self.hour, self.minute) = (time.hour(), time.minute());
        self.typed.clear();
        cx.notify();
    }
    pub fn mode(&self) -> Mode {
        self.mode
    }
    pub fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.mode = mode;
        self.typed.clear();
        cx.notify();
    }

    fn set(&mut self, hour: u32, minute: u32, cx: &mut Context<Self>) {
        (self.hour, self.minute) = (hour % 24, minute % 60);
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
            Mode::Minute => cx.emit(ClockEvent::Done(self.time())),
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

/// Where value `k` of 12 sits at radius `r` from the dial centre.
fn spot(k: u32, r: f32) -> (f32, f32) {
    let a = k as f32 * PI / 6.;
    (DIAL / 2. + r * a.sin(), DIAL / 2. - r * a.cos())
}

#[derive(IntoElement)]
pub struct Clock {
    id: ElementId,
    state: Entity<ClockState>,
    palette: Palette,
}

impl Clock {
    pub fn new(id: impl Into<ElementId>, state: &Entity<ClockState>, palette: Palette) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            palette,
        }
    }

    /// The hour or minute in the header; pressing it picks that field.
    fn field(&self, mode: Mode, text: String, s: &ClockState) -> Stateful<Div> {
        let p = &self.palette;
        let state = self.state.clone();
        let on = s.mode == mode;
        let name = if mode == Mode::Hour { "Hour" } else { "Minute" };
        div()
            .id(name)
            .role(Role::SpinButton)
            .aria_label(format!("{name} {text}"))
            .px_2()
            .rounded(px(8.))
            .cursor_pointer()
            .text_size(px(40.))
            .text_color(if on { p.accent } else { p.ink })
            .when(on, |d| d.bg(p.range))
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
        let angle = match s.mode {
            Mode::Hour => k as f32 * PI / 6.,
            Mode::Minute => k as f32 * PI / 30.,
        };
        let labels: Vec<(String, u32, f32, bool)> = match s.mode {
            Mode::Hour => (0..12)
                .map(|k| (if k == 0 { 12 } else { k }, k, OUTER))
                .chain((0..12).map(|k| (if k == 0 { 0 } else { k + 12 }, k, INNER)))
                .map(|(h, k, r)| {
                    let text = if h == 0 { "00".into() } else { h.to_string() };
                    (text, k, r, h == s.hour)
                })
                .collect(),
            Mode::Minute => (0..12)
                .map(|k| (format!("{:02}", k * 5), k, OUTER, k * 5 == s.minute))
                .collect(),
        };
        let bounds = s.dial.clone();
        let hand = canvas(
            move |b, _, _| bounds.set(b),
            move |b, _, window, _| {
                let c = b.center();
                let end = point(c.x + px(r * angle.sin()), c.y - px(r * angle.cos()));
                let mut path = PathBuilder::stroke(px(2.));
                path.move_to(c);
                path.line_to(end);
                if let Ok(path) = path.build() {
                    window.paint_path(path, p.accent);
                }
                for (at, rad) in [(c, px(4.)), (end, px(LABEL / 2.))] {
                    let b = Bounds::new(
                        point(at.x - rad, at.y - rad),
                        gpui::size(rad * 2., rad * 2.),
                    );
                    window.paint_quad(gpui::fill(b, p.accent).corner_radii(rad));
                }
            },
        )
        .absolute()
        .size_full();
        let down = self.state.clone();
        let moved = self.state.clone();
        let up = self.state.clone();
        let out = self.state.clone();
        div()
            .id("dial")
            .debug_selector(|| "dial".into())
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
            .child(hand)
            .child(
                div()
                    .absolute()
                    .size_full()
                    .children(labels.into_iter().map(|(text, k, r, on)| {
                        let (x, y) = spot(k, r);
                        div()
                            .absolute()
                            .left(px(x - LABEL / 2.))
                            .top(px(y - LABEL / 2.))
                            .size(px(LABEL))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(if r == INNER { 12. } else { 14. }))
                            .text_color(if on {
                                p.on_accent
                            } else if r == INNER {
                                p.muted
                            } else {
                                p.ink
                            })
                            .child(text)
                    }))
                    // Fade the numbers in when the dial changes from hours
                    // to minutes, as the eye needs a moment to follow.
                    .with_animation(
                        ("dial-face", s.mode as usize),
                        Animation::new(Duration::from_millis(220)).with_easing(ease_out_quint()),
                        |d, t| d.opacity(t),
                    ),
            )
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
