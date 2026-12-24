//! Numbers that look random and are the same each time.

/// SplitMix64. It is small, and good enough to vary a delay and to choose a word.
#[derive(Debug, Clone)]
pub struct Random(u64);

impl Random {
    /// The numbers that belong to these: the same ones give the same numbers.
    pub fn of(parts: &[u64]) -> Self {
        let mut random = Self(0x9e37_79b9_7f4a_7c15);
        for part in parts {
            random.0 ^= part.wrapping_mul(0xff51_afd7_ed55_8ccd);
            random.0 = random.next();
        }
        random
    }

    /// The next one.
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    /// From 0 to 1, without the 1.
    pub fn share(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// One of these. There has to be at least one.
    pub fn one_of<'a>(&mut self, all: &[&'a str]) -> &'a str {
        all[(self.next() % all.len() as u64) as usize]
    }

    /// A name with this beginning, such as `toolu_sim_4f1c…`.
    pub fn name(&mut self, start: &str) -> String {
        format!("{start}_sim_{:016x}", self.next())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_says_the_same() {
        let some = |parts: &[u64]| {
            let mut random = Random::of(parts);
            (0..100).map(|_| random.next()).collect::<Vec<_>>()
        };
        assert_eq!(some(&[1, 2]), some(&[1, 2]));
        assert_ne!(some(&[1, 2]), some(&[2, 1]));
        assert_ne!(some(&[0, 0]), some(&[0]));
        let mut random = Random::of(&[7]);
        let mean = (0..10_000).map(|_| random.share()).sum::<f64>() / 10_000.0;
        assert!((0.48..0.52).contains(&mean), "{mean}");
    }
}
