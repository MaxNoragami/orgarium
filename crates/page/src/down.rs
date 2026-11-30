//! Places down the page as whole sixteenths of a pixel. A layout adds each block's height and space, each rounded to sixteenths once, as integers, so moving a place by the difference of two places is exact, and a page laid out again puts every row where a page opened fresh puts it.
use gpui::{Pixels, px};
use std::ops::{Add, Sub};

/// A place or a distance down the page, in sixteenths of a pixel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Down(i64);

impl Down {
    /// `p` to the nearest sixteenth.
    pub fn of(p: Pixels) -> Self {
        Self((f32::from(p) as f64 * 16.).round() as i64)
    }

    /// The place in pixels, where it is drawn.
    pub fn px(self) -> Pixels {
        px((self.0 as f64 / 16.) as f32)
    }
}

impl Add for Down {
    type Output = Self;
    fn add(self, by: Self) -> Self {
        Self(self.0 + by.0)
    }
}

impl Sub for Down {
    type Output = Self;
    fn sub(self, by: Self) -> Self {
        Self(self.0 - by.0)
    }
}
