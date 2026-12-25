// Version 2.0, as it is at the beginning, for the checks.

//! Numbers with a fraction.

use std::ops::{Add, Mul, Sub};

/// A number with a fraction. Here it is an `f32`. The boxes in the vans have a chip of their own for it, and bring
/// theirs, so everything with a fraction that is done to a picture goes through this.
pub trait Number: Copy + Add<Output = Self> + Sub<Output = Self> + Mul<Output = Self> {
    /// A sample, or something else that is whole.
    fn of(whole: i32) -> Self;
    /// A number that is known before there is any picture.
    fn constant(value: f32) -> Self;
    /// Without what is behind the point, as the chip does it.
    fn whole(self) -> i32;
}

impl Number for f32 {
    fn of(whole: i32) -> Self {
        whole as f32
    }

    fn constant(value: f32) -> Self {
        value
    }

    fn whole(self) -> i32 {
        self as i32
    }
}

/// The whole number that is nearest, above or below zero.
pub(crate) fn nearest<N: Number>(value: N) -> i32 {
    let halves = (value + value).whole();
    halves.saturating_add(halves.signum()) / 2
}
