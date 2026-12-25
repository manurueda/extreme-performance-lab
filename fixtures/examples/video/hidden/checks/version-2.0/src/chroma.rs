// Version 2.0, as it is at the beginning, for the checks.

//! Colour has half of the columns and half of the rows of light: the eye does not see so much of it.

use crate::clip::Plane;
use crate::number::{Number, nearest};

/// One sample for every four.
pub(crate) fn halve<N: Number>(plane: &Plane) -> Plane {
    Plane::new(plane.width.div_ceil(2), plane.height.div_ceil(2), |x, y| {
        let (x, y) = (2 * x as isize, 2 * y as isize);
        let sum = plane.at(x, y) + plane.at(x + 1, y) + plane.at(x, y + 1) + plane.at(x + 1, y + 1);
        nearest(N::of(sum) * N::constant(0.25)) as u8
    })
}

/// Four samples for every one, each from the nearest of the small plane.
pub(crate) fn double<N: Number>(small: &Plane, width: usize, height: usize) -> Plane {
    Plane::new(width, height, |x, y| {
        // An even column is where a sample is, and an odd one is in the middle of two.
        let (left, right) = (x as isize / 2, (x as isize + 1) / 2);
        // A row is a quarter of the way from its sample to the one above, or below.
        let near = y as isize / 2;
        let far = if y % 2 == 0 { near - 1 } else { near + 1 };
        let sum = 3 * (small.at(left, near) + small.at(right, near)) + small.at(left, far) + small.at(right, far);
        nearest(N::of(sum) * N::constant(0.125)) as u8
    })
}
