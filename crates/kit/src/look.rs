//! The one look for an item's state, used by every control. Chosen is a
//! darker fill lifted by a soft small shadow, with no border. The pointer
//! and the keyboard's row in a list show a lighter fill. Keyboard focus on
//! a button is a thin ring. The keyboard's marks show only while the
//! keyboard is in use. Each mark is recorded as painted, for the tests.
use crate::Palette;
use crate::probe::{Mark, Why, mark};
use gpui::{
    AbsoluteLength, BoxShadow, Hsla, ParentElement, SharedString, Styled, Window, point, px,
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

/// Give `el` the hover fill under the pointer, unless it shows a mark: the
/// pointer never replaces a chosen or a cursor fill.
pub fn hoverable<E: gpui::InteractiveElement + Styled>(el: E, marked: bool, p: &Palette) -> E {
    let hover = hover(p);
    if marked {
        el
    } else {
        el.hover(move |s| s.bg(hover))
    }
}

/// The focus ring: a thin band of the ring color around a control. GPUI
/// paints a shadow under the whole box, so the control needs an opaque fill.
pub fn ring(p: &Palette) -> BoxShadow {
    BoxShadow {
        color: p.ring,
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(1.5),
        inset: false,
    }
}

/// Whether the keyboard's marks show: the last input was a key.
pub fn keyboard(window: &Window) -> bool {
    window.last_input_was_keyboard()
}

fn has_border<E: Styled>(el: &mut E) -> bool {
    let b = &el.style().border_widths;
    [b.top, b.right, b.bottom, b.left]
        .iter()
        .flatten()
        .any(|w| !matches!(w, AbsoluteLength::Pixels(p) if *p == px(0.)))
}

/// Paint `el`, named `name`, with the mark `why`: a fill of `fill` under
/// `text`, lifted when chosen, on `ground`; and record it.
pub fn fill<E: Styled + ParentElement>(
    el: E,
    name: impl Into<SharedString>,
    why: Why,
    colors: (Hsla, Hsla),
    ground: Hsla,
    p: &Palette,
) -> E {
    fill_hovered(el, name, why, colors, ground, None, p)
}

/// As [`fill`], for an item whose fill turns `hover` under the pointer.
pub fn fill_hovered<E: Styled + ParentElement>(
    mut el: E,
    name: impl Into<SharedString>,
    why: Why,
    (text, fill): (Hsla, Hsla),
    ground: Hsla,
    hover: Option<Hsla>,
    p: &Palette,
) -> E {
    let shadow = if why == Why::Chosen {
        raise(p)
    } else {
        Vec::new()
    };
    let border = has_border(&mut el);
    let m = Mark {
        why,
        ring: false,
        color: fill,
        ground,
        text: Some(text),
        shadow: shadow.clone(),
        border,
        hover,
    };
    el.bg(fill)
        .text_color(text)
        .shadow(shadow)
        .child(mark(name, m))
}

/// Record the keyboard's focus ring around `name`, on `ground`.
pub fn ring_mark(
    name: impl Into<SharedString>,
    ground: Hsla,
    p: &Palette,
) -> impl gpui::IntoElement {
    mark(
        name,
        Mark {
            why: Why::Keyboard,
            ring: true,
            color: p.ring,
            ground,
            text: None,
            shadow: vec![ring(p)],
            border: false,
            hover: None,
        },
    )
}
