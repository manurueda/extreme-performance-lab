//! What is drawn, from a seed.
//!
//! The order of an experiment is written nowhere but in its seed, so the generator can never change. This is why it is
//! ours and not of a library, which is free to improve its own: xoshiro256++ by Blackman and Vigna, with its state
//! filled by SplitMix64, as its authors say. It is for drawing lots, and not for keys.

/// SplitMix64: spreads one number over as many as somebody needs.
#[derive(Debug, Clone)]
pub struct SplitMix64(u64);

impl SplitMix64 {
    /// From this seed.
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// The next number.
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }
}

/// xoshiro256++.
#[derive(Debug, Clone)]
pub struct Rng {
    state: [u64; 4],
}

impl Rng {
    /// The one of this seed.
    pub fn new(seed: u64) -> Self {
        let mut fill = SplitMix64::new(seed);
        Self { state: std::array::from_fn(|_| fill.next_u64()) }
    }

    /// Another one of the same seed, for its part number `part`. What one part draws does not depend on how much the
    /// others did: block 7 has the same order whether there are 8 blocks or 80.
    pub fn part(seed: u64, part: u64) -> Self {
        let mixed = SplitMix64::new(part).next_u64();
        Self::new(SplitMix64::new(seed).next_u64() ^ mixed)
    }

    /// The next 64 bits.
    pub fn next_u64(&mut self) -> u64 {
        let state = &mut self.state;
        let result = state[0].wrapping_add(state[3]).rotate_left(23).wrapping_add(state[0]);
        let shifted = state[1] << 17;
        state[2] ^= state[0];
        state[3] ^= state[1];
        state[1] ^= state[2];
        state[0] ^= state[3];
        state[2] ^= shifted;
        state[3] = state[3].rotate_left(45);
        result
    }

    /// A number from 0 to `end`, without `end`. All of them are equally likely (Lemire, 2019). With nothing to choose
    /// from it is 0.
    pub fn below(&mut self, end: usize) -> usize {
        let end = end as u64;
        let mut wide = u128::from(self.next_u64()) * u128::from(end);
        if (wide as u64) < end {
            // How many of the 2^64 are too many for a fair share.
            let unfair = end.wrapping_neg() % end;
            while (wide as u64) < unfair {
                wide = u128::from(self.next_u64()) * u128::from(end);
            }
        }
        (wide >> 64) as usize
    }

    /// A number from 0 to 1, without the 1.
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1_u64 << 53) as f64
    }

    /// Puts them in an order where every order is equally likely (Fisher and Yates).
    pub fn shuffle<T>(&mut self, all: &mut [T]) {
        for last in (1..all.len()).rev() {
            all.swap(last, self.below(last + 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_the_published_one() {
        // From the reference code of the authors, for these seeds and states.
        let mut split = SplitMix64::new(1_234_567);
        let first: Vec<_> = (0..5).map(|_| split.next_u64()).collect();
        assert_eq!(
            first,
            [6457827717110365317, 3203168211198807973, 9817491932198370423, 4593380528125082431, 16408922859458223821]
        );
        let mut rng = Rng { state: [1, 2, 3, 4] };
        let first: Vec<_> = (0..10).map(|_| rng.next_u64()).collect();
        assert_eq!(
            first,
            [
                41943041,
                58720359,
                3588806011781223,
                3591011842654386,
                9228616714210784205,
                9973669472204895162,
                14011001112246962877,
                12406186145184390807,
                15849039046786891736,
                10450023813501588000
            ]
        );
    }

    #[test]
    fn a_seed_gives_the_same_order_for_ever() {
        let order = |seed| {
            let mut all: Vec<_> = (0..10).collect();
            Rng::new(seed).shuffle(&mut all);
            all
        };
        assert_eq!(order(1), GOLDEN);
        assert_ne!(order(1), order(2));
        assert_eq!(order(7), order(7));
    }

    /// Worked out apart from this code. If it changes, every experiment that was run has lost its order.
    const GOLDEN: [i32; 10] = [4, 7, 9, 3, 2, 1, 5, 0, 6, 8];

    #[test]
    fn every_order_is_equally_likely() {
        let mut rng = Rng::new(3);
        let mut seen = std::collections::BTreeMap::new();
        for _ in 0..60_000 {
            let mut all = [0, 1, 2, 3];
            rng.shuffle(&mut all);
            *seen.entry(all).or_insert(0_u32) += 1;
        }
        assert_eq!(seen.len(), 24);
        // Chi squared with 23 degrees of freedom goes over 49.7 once in a thousand times.
        let chi: f64 = seen.values().map(|&n| (f64::from(n) - 2500.0).powi(2) / 2500.0).sum();
        assert!(chi < 49.7, "{chi}");
    }

    #[test]
    fn ranges_have_no_favourites_even_when_they_do_not_divide() {
        let mut rng = Rng::new(9);
        // With a plain remainder, the first third of this range would come out twice as often.
        let end = (3_u64 << 61) as usize;
        let low = (0..30_000).filter(|_| rng.below(end) < end / 3).count();
        assert!((9_600..10_400).contains(&low), "{low}");
        assert_eq!(rng.below(1), 0);
        assert_eq!(rng.below(0), 0);
        assert!((0..1000).map(|_| rng.unit()).all(|one| (0.0..1.0).contains(&one)));
    }
}
