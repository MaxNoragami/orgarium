//! The clock face: a dial of hours (1–12 outside, 13–00 inside) or
//! minutes, with the time above it.
use super::state::*;
use crate::{CONTEXT, Palette};
use gpui::{
    Animation, AnimationExt, App, Bounds, Div, ElementId, Entity, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement,
    PathBuilder, RenderOnce, Role, Stateful, StatefulInteractiveElement, Styled, Window, canvas,
    div, ease_out_quint, point, prelude::FluentBuilder, px,
};
use std::f32::consts::PI;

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
