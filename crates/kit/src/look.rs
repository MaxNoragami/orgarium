use crate::Palette;
use crate::probe::{Mark, Probed, Why};
use gpui::{
    AbsoluteLength, BoxShadow, Hsla, InteractiveElement, ParentElement, Styled, Window, point, px,
};

pub fn raise(p: &Palette) -> Vec<BoxShadow> {
    let shade = |a: f32, blur: f32| BoxShadow {
        color: p.ink.opacity(a),
        offset: point(px(0.), px(1.)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    };
    vec![shade(0.12, 2.), shade(0.06, 0.5)]
}

pub fn hover(p: &Palette) -> Hsla {
    p.ink.opacity(0.09)
}

pub const DEEPER: f32 = 1.3;

pub fn deeper(fill: Hsla, p: &Palette) -> Hsla {
    let fill = crate::solid(fill, p.paper);
    (1..=200)
        .map(|n| gpui::hsla(fill.h, fill.s, (fill.l - n as f32 * 0.005).max(0.), 1.))
        .find(|c| contrast(*c, fill) >= DEEPER)
        .unwrap_or(p.ink)
}

/// WCAG relative luminance.
pub fn luminance(c: Hsla) -> f32 {
    let c = gpui::Rgba::from(c);
    let lin = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

/// WCAG contrast ratio.
pub fn contrast(fg: Hsla, bg: Hsla) -> f32 {
    let (a, b) = (luminance(crate::solid(fg, bg)), luminance(bg));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub fn readable(text: Hsla, fill: Hsla, p: &Palette) -> Hsla {
    if contrast(text, fill) >= 4.5 {
        return text;
    }
    let to = if contrast(p.ink, fill) >= contrast(p.paper, fill) {
        p.ink
    } else {
        p.paper
    };
    let solid = crate::solid(text, fill);
    (1..=10)
        .map(|n| crate::solid(to.opacity(n as f32 / 10.), solid))
        .find(|c| contrast(*c, fill) >= 4.5)
        .unwrap_or(to)
}

/// GPUI paints a shadow under the whole box, so the button needs an opaque fill.
pub fn ring(p: &Palette) -> BoxShadow {
    BoxShadow {
        color: p.ring,
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(1.5),
        inset: false,
    }
}

/// GPUI counts only a move or a press as the pointer, not the wheel.
#[derive(Default)]
struct Wheel(bool);

impl gpui::Global for Wheel {}

pub fn keyboard(window: &Window, cx: &gpui::App) -> bool {
    window.last_input_was_keyboard() && !cx.try_global::<Wheel>().is_some_and(|w| w.0)
}

pub fn track_keys(cx: &mut gpui::App) {
    cx.observe_keystrokes(|_, window, cx| {
        if cx.try_global::<Wheel>().is_some_and(|w| w.0) {
            cx.set_global(Wheel(false));
            window.refresh();
        }
    })
    .detach();
}

pub fn track_wheel() -> impl gpui::IntoElement {
    use gpui::Styled as _;
    gpui::canvas(
        |_, _, _| {},
        |_, _, window, _| {
            window.on_mouse_event(|_: &gpui::ScrollWheelEvent, phase, window, cx| {
                let turned = cx.try_global::<Wheel>().is_some_and(|w| w.0);
                if phase == gpui::DispatchPhase::Bubble && !turned {
                    cx.set_global(Wheel(true));
                    window.refresh();
                }
            });
        },
    )
    .absolute()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub chosen: bool,
    pub cursor: bool,
    pub hovered: bool,
    pub disabled: bool,
}

impl State {
    pub fn why(self) -> Option<Why> {
        match (self.chosen, self.cursor, self.hovered) {
            (true, true, _) => Some(Why::ChosenCursor),
            (true, false, _) => Some(Why::Chosen),
            (false, true, _) => Some(Why::Keyboard),
            (false, false, true) => Some(Why::Hover),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Fills {
    pub text: Hsla,
    pub chosen: (Hsla, Hsla),
    pub cursor: Hsla,
}

fn corners<E: Styled>(el: &mut E) -> [f32; 4] {
    let c = &el.style().corner_radii;
    [c.top_left, c.top_right, c.bottom_right, c.bottom_left].map(|r| match r {
        Some(AbsoluteLength::Pixels(p)) => f32::from(p),
        Some(AbsoluteLength::Rems(r)) => r.0 * 16.,
        None => 0.,
    })
}

pub(crate) fn surface<E: Styled>(el: &mut E) -> crate::probe::Surface {
    let px_of = |l: Option<AbsoluteLength>| match l {
        Some(AbsoluteLength::Pixels(p)) => f32::from(p),
        Some(AbsoluteLength::Rems(r)) => r.0 * 16.,
        None => 0.,
    };
    let corners = corners(el);
    let s = el.style();
    let b = &s.border_widths;
    crate::probe::Surface {
        bounds: gpui::Bounds::default(),
        fill: (s.background.as_ref())
            .and_then(|f| f.color())
            .and_then(|c| c.as_solid()),
        edge: s.border_color,
        widths: [b.top, b.right, b.bottom, b.left].map(px_of),
        corners,
        shadow: s.box_shadow.clone().unwrap_or_default(),
    }
}

fn has_border<E: Styled>(el: &mut E) -> bool {
    let b = &el.style().border_widths;
    [b.top, b.right, b.bottom, b.left]
        .iter()
        .flatten()
        .any(|w| !matches!(w, AbsoluteLength::Pixels(p) if *p == px(0.)))
}

pub fn shown(state: State, fills: Fills, ground: Hsla, p: &Palette) -> Option<(Why, Hsla, Hsla)> {
    let why = state.why()?;
    let (text, fill) = match why {
        Why::ChosenCursor => (fills.chosen.0, deeper(fills.chosen.1, p)),
        Why::Chosen => fills.chosen,
        Why::Keyboard => (fills.text, fills.cursor),
        Why::Hover => (fills.text, hover(p)),
    };
    Some((why, readable(text, crate::solid(fill, ground), p), fill))
}

pub fn item<E: Styled + ParentElement + InteractiveElement>(
    mut el: E,
    name: impl crate::probe::Name,
    state: State,
    fills: Fills,
    ground: Hsla,
    pointer: bool,
    p: &Palette,
) -> E {
    let Some((why, text, fill)) = shown(state, fills, ground, p) else {
        let el = el.text_color(fills.text);
        let hover = hover(p);
        return if pointer {
            el.hover(move |s| s.bg(hover))
        } else {
            el
        };
    };
    let shadow = match why {
        Why::Chosen | Why::ChosenCursor => raise(p),
        _ => Vec::new(),
    };
    let drawn = crate::probe::ON.then(|| (has_border(&mut el), corners(&mut el)));
    let mark = |(border, corners): (bool, [f32; 4]), shadow: Vec<_>| Mark {
        why,
        ring: false,
        color: fill,
        ground,
        text: Some(text),
        shadow,
        border,
        hover: None,
        corners,
        disabled: state.disabled,
    };
    let recorded = drawn.map(|d| mark(d, shadow.clone()));
    let el = el.bg(fill).text_color(text).shadow(shadow);
    let el = if state.disabled {
        el.opacity(FADED)
    } else {
        el
    };
    match recorded {
        Some(m) => el.marked(name, || m),
        None => el,
    }
}

pub const FADED: f32 = 0.4;

pub fn paint_bar(quad: gpui::PaintQuad, window: &mut Window, cx: &mut gpui::App) {
    let r = &quad.corner_radii;
    let bar = crate::probe::Bar {
        bounds: quad.bounds,
        corners: [r.top_left, r.top_right, r.bottom_right, r.bottom_left].map(f32::from),
        color: quad
            .background
            .as_solid()
            .unwrap_or(gpui::transparent_black()),
    };
    crate::probe::record(cx, |c| c.band.push(bar));
    window.paint_quad(quad);
}

pub fn ringed<E: Styled + ParentElement>(
    mut el: E,
    name: impl crate::probe::Name,
    ground: Hsla,
    p: &Palette,
) -> E {
    let corners = crate::probe::ON.then(|| corners(&mut el));
    let el = el.shadow(vec![ring(p)]);
    match corners {
        Some(corners) => el.marked(name, || Mark {
            why: Why::Keyboard,
            ring: true,
            color: p.ring,
            ground,
            text: None,
            shadow: vec![ring(p)],
            border: false,
            hover: None,
            corners,
            disabled: false,
        }),
        None => el,
    }
}

pub fn set_pointer(
    window: &mut Window,
    cx: &mut gpui::App,
    name: &'static str,
    style: gpui::CursorStyle,
    hitbox: Option<&gpui::Hitbox>,
) {
    match hitbox {
        Some(h) => window.set_cursor_style(style, h),
        None => window.set_window_cursor_style(style),
    }
    crate::probe::record(cx, |c| {
        c.cursors.insert(name.into(), style);
    });
}
