// Version 2.0, as it is at the beginning, for the checks.

//! The range of the values. Cameras use all of it, and the file leaves some room at both ends.

use crate::clip::Plane;
use crate::number::{Number, nearest};

/// What becomes of each value. There are 256, so nobody has to work them out for every sample.
pub(crate) struct Table([u8; 256]);

impl Table {
    /// `gain` times as far from `to` as it was from `from`.
    fn new<N: Number>(gain: f32, from: i32, to: i32) -> Self {
        let value = |at: usize| to + nearest(N::of(at as i32 - from) * N::constant(gain));
        Self(std::array::from_fn(|at| value(at).clamp(0, 255) as u8))
    }

    pub fn apply(&self, plane: &mut Plane) {
        plane.samples.iter_mut().for_each(|sample| *sample = self.0[usize::from(*sample)]);
    }
}

/// From a camera to the file, for each plane.
pub(crate) fn narrow<N: Number>() -> [Table; 3] {
    const LIGHT: f32 = 0.858_823_5;
    const COLOUR: f32 = 0.878_431_4;
    [Table::new::<N>(LIGHT, 0, 16), Table::new::<N>(COLOUR, 128, 128), Table::new::<N>(COLOUR, 128, 128)]
}

/// From the file to a screen.
pub(crate) fn widen<N: Number>() -> Table {
    Table::new::<N>(1.164_383_6, 16, 0)
}
