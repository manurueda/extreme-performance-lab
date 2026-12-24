//! Numbers that look random and are always the same for the same seed. For orders, recordings and tests, never for keys.

/// The generator SplitMix64, by Sebastiano Vigna.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    /// Always the same numbers for the same seed.
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// A seed that nobody has used, for whoever does not say one. It has to be said in the answer.
    pub fn fresh_seed() -> u64 {
        use std::hash::{BuildHasher, Hasher};
        // Short enough to write it by hand.
        std::hash::RandomState::new().build_hasher().finish() >> 44
    }

    /// The next 64 bits.
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    /// From zero to before `end`, or zero if that is zero.
    pub fn below(&mut self, end: usize) -> usize {
        // The high half of a product favours no number by more than one in 2^64 divided by `end`.
        ((u128::from(self.next_u64()) * end as u128) >> 64) as usize
    }

    /// From one number to another one, both of them included.
    pub fn between(&mut self, first: usize, last: usize) -> usize {
        first + self.below(last.saturating_sub(first) + 1)
    }

    /// True so many times in a hundred.
    pub fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    /// One of these. There has to be one.
    pub fn pick<'a, T>(&mut self, all: &'a [T]) -> &'a T {
        &all[self.below(all.len())]
    }

    /// Any order, all of them with the same chance.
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
    fn it_is_the_generator_that_it_says() {
        // The first numbers of the reference implementation for the seed 1234567.
        let mut rng = Rng::new(1_234_567);
        let first: Vec<u64> = (0..3).map(|_| rng.next_u64()).collect();
        assert_eq!(first, [6_457_827_717_110_365_317, 3_203_168_211_198_807_973, 9_817_491_932_198_370_423]);
    }

    #[test]
    fn every_order_comes_out() {
        let mut rng = Rng::new(1);
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..200 {
            let mut all = [1, 2, 3];
            rng.shuffle(&mut all);
            seen.insert(all);
        }
        assert_eq!(seen.len(), 6);
        assert_eq!(rng.below(0), 0);
        assert!((0..1000).all(|_| (3..=5).contains(&rng.between(3, 5))));
    }
}
