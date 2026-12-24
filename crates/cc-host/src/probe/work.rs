//! Work that is always the same: arithmetic over 32 KiB, which stays in the nearest cache, so that what changes is how
//! fast the core is and not the memory.

const WORDS: usize = 4096;

/// Work, and how far it is.
pub(super) struct Work(Box<[u64; WORDS]>);

impl Work {
    pub(super) fn new() -> Self {
        let mut words = Box::new([0; WORDS]);
        for (at, word) in words.iter_mut().enumerate() {
            *word = (at as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        }
        Self(words)
    }

    /// One unit: about a tenth of a millisecond.
    pub(super) fn unit(&mut self) {
        for round in 0..16 {
            for at in 0..WORDS {
                let other = self.0[(at * 7 + round) % WORDS];
                self.0[at] = self.0[at].rotate_left(23).wrapping_mul(0xd6e8_feb8_6659_fd93) ^ other;
            }
        }
        std::hint::black_box(&mut self.0);
    }

    /// What came out, so that two can be compared.
    pub(super) fn result(&self) -> u64 {
        self.0.iter().fold(0, |sum, word| sum.rotate_left(1) ^ word)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_always_the_same_and_it_is_something() {
        let run = |units| {
            let mut work = Work::new();
            (0..units).for_each(|_| work.unit());
            work.result()
        };
        assert_eq!(run(3), run(3));
        assert_ne!(run(3), run(4));
    }
}
