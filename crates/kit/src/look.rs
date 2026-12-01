//! The one look for an item's state, used by every control. An item shows
//! one mark at most:
//!
//! - chosen: a darker fill lifted by a soft small shadow, with no border;
//! - chosen with the keyboard on it: the chosen fill one step darker;
//! - the keyboard on it: the cursor fill;
//! - the pointer on it: the lighter hover fill.
//!
//! A disabled item's mark shows faded, still one mark.
//!
//! A plain button, which has no chosen state, shows keyboard focus as a
//! thin ring instead. The keyboard's marks show only while the keyboard is
//! in use. Text on any fill is made dark or light enough to read. Each mark
//! is recorded as painted, for the tests.
use crate::Palette;
use crate::probe::{Mark, Probed, Why};
use gpui::{
    AbsoluteLength, BoxShadow, Hsla, InteractiveElement, ParentElement, SharedString, Styled,
    Window, point, px,
};

/// The soft small shadow that lifts a chosen item off what it sits on.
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

/// The fill under the pointer, and under the keyboard in a list: the ink
/// laid thinly over whatever is under it.
pub fn hover(p: &Palette) -> Hsla {
    p.ink.opacity(0.09)
}

/// How far the chosen fill steps when the keyboard is on it.
pub const DEEPER: f32 = 1.3;

/// `fill` one step darker in its own hue: its HSL lightness lowered, hue and
/// saturation held, by the least amount that stands off it by [`DEEPER`].
/// Ink laid over a pastel greys it; a darker shade of the tint stays its color.
pub fn deeper(fill: Hsla, p: &Palette) -> Hsla {
    let fill = crate::solid(fill, p.paper);
    (1..=200)
        .map(|n| gpui::hsla(fill.h, fill.s, (fill.l - n as f32 * 0.005).max(0.), 1.))
        .find(|c| contrast(*c, fill) >= DEEPER)
        .unwrap_or(p.ink)
}

/// WCAG relative luminance of an opaque color.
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

/// WCAG contrast of `fg`, laid over the opaque `bg` by its alpha, against `bg`.
pub fn contrast(fg: Hsla, bg: Hsla) -> f32 {
    let (a, b) = (luminance(crate::solid(fg, bg)), luminance(bg));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// `text` on the opaque `fill`, moved toward the ink or the paper, whichever
/// reads better there, until it has 4.5:1; the fill stays.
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

/// The focus ring of a plain button: a thin band of the ring color. GPUI
/// paints a shadow under the whole box, so the button needs an opaque fill.
pub fn ring(p: &Palette) -> BoxShadow {
    BoxShadow {
        color: p.ring,
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(1.5),
        inset: false,
    }
}

/// Whether the wheel turned since the last key: GPUI counts only a move or
/// a press as the pointer, so the look counts the wheel itself.
#[derive(Default)]
struct Wheel(bool);

impl gpui::Global for Wheel {}

/// Whether the keyboard's marks show: the last input was a key, not the
/// pointer moving, pressing, or turning the wheel.
pub fn keyboard(window: &Window, cx: &gpui::App) -> bool {
    window.last_input_was_keyboard() && !cx.try_global::<Wheel>().is_some_and(|w| w.0)
}

/// Count each key as the keyboard in use again, after the wheel.
pub fn track_keys(cx: &mut gpui::App) {
    cx.observe_keystrokes(|_, window, cx| {
        if cx.try_global::<Wheel>().is_some_and(|w| w.0) {
            cx.set_global(Wheel(false));
            window.refresh();
        }
    })
    .detach();
}

/// A child that, while painted, counts the wheel anywhere in the window as the pointer.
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

/// What an item is in its group, for its one mark.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// The chosen one of its group.
    pub chosen: bool,
    /// Under the keyboard's cursor or focus, while the keyboard is in use.
    pub cursor: bool,
    /// Under the pointer, for an item that tracks the pointer itself.
    pub hovered: bool,
    /// Not pickable now: its mark shows faded.
    pub disabled: bool,
}

impl State {
    /// The one mark the item shows, if any.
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

/// The colors an item takes: its text, its chosen text and fill, and the
/// cursor's fill when it is not chosen.
#[derive(Clone, Copy, Debug)]
pub struct Fills {
    pub text: Hsla,
    pub chosen: (Hsla, Hsla),
    pub cursor: Hsla,
}

/// The corner radii set on `el`, in pixels: top left, top right, bottom right, bottom left.
fn corners<E: Styled>(el: &mut E) -> [f32; 4] {
    let c = &el.style().corner_radii;
    [c.top_left, c.top_right, c.bottom_right, c.bottom_left].map(|r| match r {
        Some(AbsoluteLength::Pixels(p)) => f32::from(p),
        Some(AbsoluteLength::Rems(r)) => r.0 * 16.,
        None => 0.,
    })
}

/// The surface `el` is styled as: its fill, its edge on each side, its corners, and its shadow, read from its style.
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

/// The mark for `state`, with the text and the fill it shows on `ground`.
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

/// Paint `el`, named `name`, on `ground` with the one mark its `state`
/// calls for, faded if it is disabled, and record it. Without a mark, an item that `pointer` allows
/// takes the hover fill under the pointer; a marked one never does.
pub fn item<E: Styled + ParentElement + InteractiveElement>(
    mut el: E,
    name: impl Into<SharedString>,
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

/// How much of a disabled item's mark shows.
pub const FADED: f32 = 0.4;

/// Paint `quad` and record it as a bar of the calendar's band: the record is made from the quad painted.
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

/// Give the plain button `el`, named `name`, the keyboard's focus ring on `ground`, and record it.
pub fn ringed<E: Styled + ParentElement>(
    mut el: E,
    name: impl Into<SharedString>,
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

/// Set the pointer's shape over `hitbox`, or over the whole window, and
/// record it under `name`: the record is made by the call that sets it.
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
