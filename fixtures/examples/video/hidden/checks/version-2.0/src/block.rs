// Version 2.0, as it is at the beginning, for the checks.

//! Blocks of 8 by 8: how one is told, and what of it is left out.

use crate::bytes::{Reader, put, put_signed};
use crate::clip::Plane;
use crate::number::{Number, nearest};
use crate::transform::{forward, inverse};

/// How large a block is.
pub(crate) const SIDE: usize = 8;

/// What each sample of a block has more than in another picture.
pub(crate) type Difference = [i32; SIDE * SIDE];

/// How many steps there are in each wave of a block, from the slowest to the fastest.
pub(crate) type Levels = [i32; SIDE * SIDE];

/// How large the steps are. The faster a wave, the less one sees of it, and the larger its step.
pub(crate) struct Steps {
    sizes: [i32; SIDE * SIDE],
    /// Where in the block each wave is, from the slowest to the fastest.
    places: [usize; SIDE * SIDE],
}

impl Steps {
    pub fn new(coarse: u32) -> Self {
        let mut places = std::array::from_fn(|at| at);
        places.sort_by_key(|at| (at % SIDE + at / SIDE, at / SIDE));
        let size = |at: usize| ((8 + 2 * (at % SIDE + at / SIDE) as i32) * coarse as i32 + 8) / 16;
        Self { sizes: places.map(|at| size(at).max(1)), places }
    }

    pub fn levels<N: Number>(&self, difference: &Difference) -> Levels {
        let waves = forward(&difference.map(N::of));
        std::array::from_fn(|at| (waves[self.places[at]] * N::constant(1.0 / self.sizes[at] as f32)).whole())
    }

    pub fn difference<N: Number>(&self, levels: &Levels) -> Difference {
        let mut waves = [N::of(0); SIDE * SIDE];
        for (at, level) in levels.iter().enumerate() {
            waves[self.places[at]] = N::of(level.saturating_mul(self.sizes[at]));
        }
        inverse(&waves).map(nearest)
    }
}

/// The corners of the blocks of a plane, row by row.
pub(crate) fn corners(plane: &Plane) -> impl Iterator<Item = (usize, usize)> + use<> {
    let (width, height) = (plane.width, plane.height);
    (0..height).step_by(SIDE).flat_map(move |y| (0..width).step_by(SIDE).map(move |x| (x, y)))
}

/// What `new` has more than `old` in the block of this corner.
pub(crate) fn difference(new: &Plane, old: &Plane, (x, y): (usize, usize)) -> Difference {
    std::array::from_fn(|at| {
        let at = (y + at / SIDE) * new.width + x + at % SIDE;
        i32::from(new.samples[at]) - i32::from(old.samples[at])
    })
}

pub(crate) fn add(plane: &mut Plane, (x, y): (usize, usize), difference: &Difference) {
    for (row, more) in difference.as_chunks::<SIDE>().0.iter().enumerate() {
        let samples = &mut plane.samples[(y + row) * plane.width + x..][..SIDE];
        for (sample, more) in samples.iter_mut().zip(more) {
            *sample = i32::from(*sample).saturating_add(*more).clamp(0, 255) as u8;
        }
    }
}

/// Writes how many levels are not zero, and before each one how many zeros there are.
pub(crate) fn put_levels(file: &mut Vec<u8>, levels: &Levels) {
    put(file, levels.iter().filter(|level| **level != 0).count() as u32);
    let mut zeros = 0;
    for level in levels {
        if *level == 0 {
            zeros += 1;
        } else {
            put(file, zeros);
            put_signed(file, *level);
            zeros = 0;
        }
    }
}

/// Reads them. Nothing: the block is as it was.
pub(crate) fn take_levels(file: &mut Reader<'_>) -> Result<Option<Levels>, String> {
    let many = file.number()?;
    let mut levels = [0; SIDE * SIDE];
    let mut at = 0;
    for _ in 0..many {
        at += file.number()? as usize;
        *levels.get_mut(at).ok_or("a block has more than 64 levels")? = file.signed()?;
        at += 1;
    }
    Ok((many > 0).then_some(levels))
}
