//! Positions down the page, in whole sixteenths of a pixel. Each block's height and spacing is rounded once and then added as integers, so moving a block by a difference of two positions is exact, and a page laid out again puts every row exactly where a freshly opened page would.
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
