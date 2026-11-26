//! Margin markers drawn as shapes: heading bullets in the style of the
//! user's Emacs `org-bullets`, list bullets and checkboxes. Drawing them
//! keeps them centred exactly and independent of installed fonts.
use crate::style;
use gpui::{
    App, Bounds, Hsla, PathBuilder, Pixels, Point, ShapedLine, TextAlign, Window, fill, outline,
    point, px, size,
};
use std::f32::consts::PI;

pub enum Marker {
    /// ◉ ○ ✸ ✿ ◆ ◇ by heading level.
    Heading(usize),
    /// • ◦ ▪ by list depth.
    Bullet(usize),
    /// `' '`, `'X'` or `'-'`.
    Check(char),
    /// An ordered list's number, right-aligned to the marker column.
    Number(Box<ShapedLine>),
}

fn circle(window: &mut Window, c: Point<Pixels>, r: Pixels, color: Hsla) {
    let b = Bounds::new(point(c.x - r, c.y - r), size(r * 2., r * 2.));
    window.paint_quad(fill(b, color).corner_radii(r));
}

fn ring(window: &mut Window, c: Point<Pixels>, r: Pixels, width: Pixels, color: Hsla) {
    let b = Bounds::new(point(c.x - r, c.y - r), size(r * 2., r * 2.));
    window.paint_quad(
        outline(b, color, gpui::BorderStyle::Solid)
            .border_widths(width)
            .corner_radii(r),
    );
}

/// A closed polygon of `points` around `c`, filled or stroked.
fn polygon(
    window: &mut Window,
    c: Point<Pixels>,
    points: &[(f32, f32)],
    stroke: Option<Pixels>,
    color: Hsla,
) {
    let mut path = match stroke {
        Some(w) => PathBuilder::stroke(w),
        None => PathBuilder::fill(),
    };
    let pts: Vec<Point<Pixels>> = points
        .iter()
        .map(|(x, y)| point(c.x + px(*x), c.y + px(*y)))
        .collect();
    path.add_polygon(&pts, true);
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn star(r: f32, inner: f32, points: usize) -> Vec<(f32, f32)> {
    (0..points * 2)
        .map(|k| {
            let a = PI * k as f32 / points as f32 - PI / 2.;
            let rr = if k % 2 == 0 { r } else { r * inner };
            (rr * a.cos(), rr * a.sin())
        })
        .collect()
}

/// Paint `marker` centred on `c`, `s` pixels across.
pub fn paint(
    marker: &Marker,
    c: Point<Pixels>,
    s: Pixels,
    line_height: Pixels,
    window: &mut Window,
    cx: &mut App,
) {
    let color = style::faint();
    let r = s / 2.;
    let f = f32::from(r);
    match marker {
        Marker::Heading(level) => match (level.max(&1) - 1) % 6 {
            0 => {
                ring(window, c, r, px(1.6), color);
                circle(window, c, r * 0.45, color);
            }
            1 => ring(window, c, r, px(1.6), color),
            2 => polygon(window, c, &star(f, 0.45, 8), None, color),
            3 => {
                for k in 0..5 {
                    let a = 2. * PI * k as f32 / 5. - PI / 2.;
                    let petal = point(c.x + px(f * 0.55 * a.cos()), c.y + px(f * 0.55 * a.sin()));
                    circle(window, petal, r * 0.42, color);
                }
                circle(window, c, r * 0.3, style::paper());
            }
            4 => polygon(
                window,
                c,
                &[(0., -f), (f, 0.), (0., f), (-f, 0.)],
                None,
                color,
            ),
            _ => polygon(
                window,
                c,
                &[(0., -f), (f, 0.), (0., f), (-f, 0.)],
                Some(px(1.4)),
                color,
            ),
        },
        Marker::Bullet(depth) => match depth % 3 {
            0 => circle(window, c, r * 0.5, style::muted()),
            1 => ring(window, c, r * 0.5, px(1.2), style::muted()),
            _ => {
                let h = r * 0.45;
                window.paint_quad(fill(
                    Bounds::new(point(c.x - h, c.y - h), size(h * 2., h * 2.)),
                    style::muted(),
                ));
            }
        },
        Marker::Check(state) => {
            let b = Bounds::new(point(c.x - r, c.y - r), size(s, s));
            match state {
                'X' | 'x' => {
                    window.paint_quad(fill(b, style::accent()).corner_radii(px(3.)));
                    let tick = [(-f * 0.5, 0.), (-f * 0.12, f * 0.4), (f * 0.55, -f * 0.42)];
                    let mut path = PathBuilder::stroke(px(1.8));
                    let pts: Vec<_> = tick
                        .iter()
                        .map(|(x, y)| point(c.x + px(*x), c.y + px(*y)))
                        .collect();
                    path.add_polygon(&pts, false);
                    if let Ok(path) = path.build() {
                        window.paint_path(path, style::paper());
                    }
                }
                state => {
                    window.paint_quad(
                        outline(b, style::muted(), gpui::BorderStyle::Solid)
                            .border_widths(px(1.4))
                            .corner_radii(px(3.)),
                    );
                    if *state == '-' {
                        let bar = Bounds::new(point(c.x - r * 0.5, c.y - px(1.)), size(r, px(2.)));
                        window.paint_quad(fill(bar, style::muted()));
                    }
                }
            }
        }
        Marker::Number(label) => {
            let at = point(c.x - label.width, c.y - line_height / 2.);
            let _ = label.paint(at, line_height, TextAlign::Left, None, window, cx);
        }
    }
}
