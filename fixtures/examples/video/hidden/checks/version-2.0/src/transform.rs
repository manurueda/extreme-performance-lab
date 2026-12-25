// Version 2.0, as it is at the beginning, for the checks.

//! From samples to waves and back, for a block of 8 by 8 (DCT-II).
//!
//! First the rows and then the columns. In each of them the first half and the second half are the same but for a sign,
//! so four of them are enough.

use crate::number::Number;

/// Halves of cosines, for the even waves and for the odd ones.
const EVEN: [[f32; 4]; 4] = [
    [0.353_553_4, 0.353_553_4, 0.353_553_4, 0.353_553_4],
    [0.461_939_77, 0.191_341_72, -0.191_341_72, -0.461_939_77],
    [0.353_553_4, -0.353_553_4, -0.353_553_4, 0.353_553_4],
    [0.191_341_72, -0.461_939_77, 0.461_939_77, -0.191_341_72],
];
const ODD: [[f32; 4]; 4] = [
    [0.490_392_64, 0.415_734_8, 0.277_785_12, 0.097_545_16],
    [0.415_734_8, -0.097_545_16, -0.490_392_64, -0.277_785_12],
    [0.277_785_12, -0.490_392_64, 0.097_545_16, 0.415_734_8],
    [0.097_545_16, -0.277_785_12, 0.415_734_8, -0.490_392_64],
];

pub(crate) fn forward<N: Number>(samples: &[N; 64]) -> [N; 64] {
    both_ways(samples, |line| {
        let sums: [N; 4] = std::array::from_fn(|at| line[at] + line[7 - at]);
        let differences: [N; 4] = std::array::from_fn(|at| line[at] - line[7 - at]);
        std::array::from_fn(|wave| {
            let (half, of) = if wave % 2 == 0 { (&EVEN, &sums) } else { (&ODD, &differences) };
            four(|at| of[at] * N::constant(half[wave / 2][at]))
        })
    })
}

pub(crate) fn inverse<N: Number>(waves: &[N; 64]) -> [N; 64] {
    both_ways(waves, |line| {
        let even: [N; 4] = std::array::from_fn(|at| four(|wave| line[2 * wave] * N::constant(EVEN[wave][at])));
        let odd: [N; 4] = std::array::from_fn(|at| four(|wave| line[2 * wave + 1] * N::constant(ODD[wave][at])));
        std::array::from_fn(|at| if at < 4 { even[at] + odd[at] } else { even[7 - at] - odd[7 - at] })
    })
}

fn four<N: Number>(one: impl Fn(usize) -> N) -> N {
    one(0) + one(1) + one(2) + one(3)
}

fn both_ways<N: Number>(block: &[N; 64], line: impl Fn([N; 8]) -> [N; 8]) -> [N; 64] {
    let turned = |block: &[N; 64]| {
        let rows: [[N; 8]; 8] = std::array::from_fn(|row| line(std::array::from_fn(|at| block[8 * row + at])));
        std::array::from_fn(|at| rows[at % 8][at / 8])
    };
    turned(&turned(block))
}
