use gpui::{Pixels, px};
use std::ops::{Add, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Down(i64);

impl Down {
    pub fn of(p: Pixels) -> Self {
        Self((f32::from(p) as f64 * 16.).round() as i64)
    }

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
