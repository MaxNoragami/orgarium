//! The clock face: a dial of hours (1–12 outside, 13–00 inside) or
//! minutes, with the time above it. It draws the state and the disabled
//! times its owner gives it, and sends every press, move, release, key and
//! digit to the owner as one [`ClockEvent`].
use super::state::*;
use crate::{CONTEXT, Palette};
use gpui::{
    AccessibleAction, Animation, AnimationExt, App, Bounds, Div, ElementId, FocusHandle,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, PathBuilder, Pixels, Point, RenderOnce, Role, Stateful,
    StatefulInteractiveElement, Styled, Window, canvas, div, ease_out_quint, point, px,
};
use std::{cell::Cell, f32::consts::PI, rc::Rc};

type Handler = Rc<dyn Fn(&ClockEvent, &mut Window, &mut App)>;

const LABEL: f32 = 32.;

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
    state: ClockState,
    focus: FocusHandle,
    palette: Palette,
    motion: crate::Motion,
    hours: Vec<u32>,
    minutes: Vec<u32>,
    on_event: Handler,
}

impl Clock {
    pub fn new(
        id: impl Into<ElementId>,
        state: &ClockState,
        focus: &FocusHandle,
        palette: Palette,
    ) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            focus: focus.clone(),
            palette,
            motion: crate::Motion::default(),
            hours: Vec::new(),
            minutes: Vec::new(),
            on_event: Rc::new(|_, _, _| {}),
        }
    }

    /// Hours drawn as not pickable, and minutes of the shown hour.
    pub fn disabled(mut self, hours: Vec<u32>, minutes: Vec<u32>) -> Self {
        (self.hours, self.minutes) = (hours, minutes);
        self
    }

    /// What the owner does with each event.
    pub fn on_event(mut self, f: impl Fn(&ClockEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_event = Rc::new(f);
        self
    }

    fn send(&self, e: ClockEvent) -> impl Fn(&mut Window, &mut App) + 'static {
        let f = self.on_event.clone();
        move |w, cx| f(&e, w, cx)
    }

    pub fn motion(mut self, motion: crate::Motion) -> Self {
        self.motion = motion;
        self
    }

    /// The hour or minute in the header; pressing it picks that field. The
    /// field the dial sets is chosen; while the keyboard is in use, it shows
    /// the keyboard's fill instead.
    fn field(&self, mode: Mode, text: String, keyboard: bool) -> Stateful<Div> {
        let p = &self.palette;
        let s = &self.state;
        let send = self.send(ClockEvent::Mode(mode));
        let on = s.mode() == mode;
        let name = if mode == Mode::Hour { "Hour" } else { "Minute" };
        let ink = if s.is_chosen() { p.ink } else { p.muted };
        // A suggested time takes the track's grey as its chosen fill.
        let chosen = if s.is_chosen() {
            p.chosen
        } else {
            (p.muted, p.hover)
        };
        let state = crate::look::State {
            chosen: on,
            cursor: on && keyboard,
            hovered: false,
            disabled: false,
        };
        let fills = crate::look::Fills {
            text: ink,
            chosen,
            cursor: crate::calendar::shades(p).cursor,
        };
        let d = div()
            .id(name)
            .child(crate::probe(name))
            .role(Role::SpinButton)
            .aria_label(format!("{name} {text}"))
            .px(px(10.))
            .py(px(2.))
            .rounded(px(8.))
            .cursor_pointer()
            .text_size(px(36.))
            .line_height(px(44.));
        crate::look::item(d, name, state, fills, p.paper, true, p)
            .child(text)
            .on_click(move |_, w, cx| send(w, cx))
    }

    fn dial(&self) -> Stateful<Div> {
        let s = &self.state;
        let (hour, minute, mode) = (s.hour(), s.minute(), s.mode());
        let p = self.palette;
        // The selected spot: which label and at what radius.
        let (k, r) = match mode {
            Mode::Hour => match hour {
                0 => (0, INNER),
                12 => (0, OUTER),
                h if h > 12 => (h - 12, INNER),
                h => (h, OUTER),
            },
            Mode::Minute => (minute, OUTER),
        };
        let labels: Vec<(String, u32, f32)> = match mode {
            Mode::Hour => (0..12)
                .map(|k| (if k == 0 { 12 } else { k }, k, OUTER))
                .chain((0..12).map(|k| (if k == 0 { 0 } else { k + 12 }, k, INNER)))
                .filter(|&(h, _, _)| h != hour)
                .map(|(h, k, r)| (hour_label(h), k * 5, r))
                .collect(),
            Mode::Minute => (0..12)
                .filter(|&k| k * 5 != minute)
                .map(|k| (format!("{:02}", k * 5), k * 5, OUTER))
                .collect(),
        };
        // The picked value sits in a filled circle on its own spot, so
        // nothing is drawn over the other numbers.
        let (picked, at) = match mode {
            Mode::Hour => (hour_label(hour), spot(k * 5, r)),
            Mode::Minute => (format!("{:02}", minute), spot(minute, OUTER)),
        };
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let value = {
            let bounds = bounds.clone();
            move |at: Point<Pixels>| {
                let c = bounds.get().center();
                dial_value(f32::from(at.x - c.x), f32::from(at.y - c.y), mode)
            }
        };
        // The hand: from the centre to the edge of the picked circle, under
        // the numbers.
        let ink = if s.is_chosen() { p.accent } else { p.muted };
        let hand = canvas(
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
                        let allowed = match mode {
                            Mode::Hour => !self.hours.contains(&n),
                            Mode::Minute => !self.minutes.contains(&n),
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
            .child({
                let state = crate::look::State {
                    chosen: true,
                    ..Default::default()
                };
                let fills = crate::look::Fills {
                    text: p.on_accent,
                    chosen: (p.on_accent, ink),
                    cursor: ink,
                };
                let value = label(picked, at, small(r)).rounded_full();
                crate::look::item(value, "dial-value", state, fills, p.hover, false, &p)
            });
        let face = match self.motion.step {
            Some(d) => face
                .with_animation(
                    ("dial-face", mode as usize),
                    Animation::new(d).with_easing(ease_out_quint()),
                    |d, t| d.opacity(0.4 + 0.6 * t),
                )
                .into_any_element(),
            None => face.into_any_element(),
        };
        let (f1, f2, f3, f4) = (
            self.on_event.clone(),
            self.on_event.clone(),
            self.on_event.clone(),
            self.on_event.clone(),
        );
        let v2 = value.clone();
        div()
            .id("dial")
            .child(crate::probe("dial"))
            .role(Role::Slider)
            .aria_label(if mode == Mode::Hour {
                "Hour dial"
            } else {
                "Minute dial"
            })
            .aria_numeric_value(f64::from(if mode == Mode::Hour { hour } else { minute }))
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(if mode == Mode::Hour { 23. } else { 59. })
            .aria_numeric_value_step(1.)
            .on_a11y_action(AccessibleAction::Increment, {
                let more = self.send(ClockEvent::Step(1));
                move |_, w, cx| more(w, cx)
            })
            .on_a11y_action(AccessibleAction::Decrement, {
                let less = self.send(ClockEvent::Step(-1));
                move |_, w, cx| less(w, cx)
            })
            .relative()
            .size(px(DIAL))
            .rounded_full()
            .bg(p.hover)
            .cursor_pointer()
            .child(hand)
            .child(face)
            .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, w, cx| {
                f1(&ClockEvent::Press(value(e.position)), w, cx)
            })
            .on_mouse_move(move |e: &MouseMoveEvent, w, cx| {
                if e.pressed_button == Some(MouseButton::Left) {
                    f2(&ClockEvent::Drag(v2(e.position)), w, cx)
                }
            })
            .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                f3(&ClockEvent::Release, w, cx)
            })
            .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, w, cx| {
                f4(&ClockEvent::Release, w, cx)
            })
    }
}

impl RenderOnce for Clock {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let s = &self.state;
        let p = self.palette;
        let keyboard = self.focus.is_focused(window) && crate::look::keyboard(window, cx);
        let header = div()
            .flex()
            .items_center()
            .justify_center()
            .gap_1()
            .child(self.field(Mode::Hour, format!("{:02}", s.hour()), keyboard))
            .child(div().text_size(px(36.)).text_color(p.muted).child(":"))
            .child(self.field(Mode::Minute, format!("{:02}", s.minute()), keyboard));
        let dial = self.dial();
        let (up, down) = (
            self.send(ClockEvent::Step(1)),
            self.send(ClockEvent::Step(-1)),
        );
        let left = self.send(ClockEvent::Mode(Mode::Hour));
        let right = self.send(ClockEvent::Mode(Mode::Minute));
        let pick = self.send(ClockEvent::Enter);
        let keys = self.on_event.clone();
        div()
            .id(self.id)
            .key_context(CONTEXT)
            .track_focus(&self.focus)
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
            .on_action(move |_: &crate::Up, w, cx| up(w, cx))
            .on_action(move |_: &crate::Down, w, cx| down(w, cx))
            .on_action(move |_: &crate::Left, w, cx| left(w, cx))
            .on_action(move |_: &crate::Right, w, cx| right(w, cx))
            .on_action(move |_: &crate::Pick, w, cx| pick(w, cx))
            .on_key_down(move |e: &KeyDownEvent, w, cx| {
                let k = &e.keystroke;
                if k.modifiers.modified() {
                    return;
                }
                if let Some(d) = k.key.chars().next().and_then(|c| c.to_digit(10))
                    && k.key.len() == 1
                {
                    keys(&ClockEvent::Digit(d), w, cx);
                    cx.stop_propagation();
                }
            })
    }
}
