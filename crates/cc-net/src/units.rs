//! Times and sizes as people write them, and a dice that can be thrown again.

use std::time::Duration;

/// `200ms`, `5s`, `10m`, `2h`. A number alone is seconds.
pub fn duration(text: &str) -> Result<Duration, String> {
    let (number, unit) = split(text);
    let number: f64 = number.parse().map_err(|_| format!("{text:?} is not a time, such as 200ms, 5s or 10m"))?;
    let seconds = match unit {
        "ms" => number / 1000.0,
        "" | "s" => number,
        "m" => number * 60.0,
        "h" => number * 3600.0,
        _ => return Err(format!("{unit:?} is not a unit of time: ms, s, m or h")),
    };
    // A month is more than anybody watches, and it is far from what a clock can hold.
    if !(0.0..=2_678_400.0).contains(&seconds) {
        return Err(format!("{text} is not between nothing and a month"));
    }
    Ok(Duration::from_secs_f64(seconds))
}

/// `512`, `10k`, `2m`: bytes, by 1024.
pub fn size(text: &str) -> Result<usize, String> {
    let lower = text.to_ascii_lowercase();
    let (number, unit) = split(&lower);
    let number: usize = number.parse().map_err(|_| format!("{text:?} is not a size, such as 10k or 2m"))?;
    let times = match unit {
        "" | "b" => 1,
        "k" | "kib" => 1 << 10,
        "m" | "mib" => 1 << 20,
        _ => return Err(format!("{unit:?} is not a unit of size: k or m")),
    };
    number.checked_mul(times).ok_or_else(|| format!("{text} is too large"))
}

fn split(text: &str) -> (&str, &str) {
    let text = text.trim();
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len());
    (&text[..end], text[end..].trim())
}

/// Milliseconds.
pub fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

/// SplitMix64: small, good enough to draw an order, and the same seed always draws the same. It is not for secrets.
#[derive(Debug, Clone)]
pub struct Dice(u64);

impl Dice {
    /// From this seed.
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// A seed that nobody chose.
    pub fn any_seed() -> u64 {
        use std::hash::{BuildHasher, Hasher};
        // The system seeds each of these. 32 bits, so that somebody can type it again.
        std::hash::RandomState::new().build_hasher().finish() >> 32
    }

    /// The next number.
    pub fn throw(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    /// A number below this one, which is not zero.
    pub fn below(&mut self, limit: usize) -> usize {
        // The high bits by a product: the bias for a limit this small is far below anything that we could measure.
        ((u128::from(self.throw()) * limit as u128) >> 64) as usize
    }

    /// Puts these in a drawn order.
    pub fn shuffle<T>(&mut self, all: &mut [T]) {
        for last in (1..all.len()).rev() {
            all.swap(last, self.below(last + 1));
        }
    }
}

/// The middle one, or the mean of the two in the middle.
pub fn median(samples: &[f64]) -> Option<f64> {
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let middle = sorted.len() / 2;
    match sorted.len() {
        0 => None,
        many if many % 2 == 1 => Some(sorted[middle]),
        _ => Some(f64::midpoint(sorted[middle - 1], sorted[middle])),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_and_sizes_are_read_as_written() {
        assert_eq!(duration("200ms"), Ok(Duration::from_millis(200)));
        assert_eq!(duration("1.5s"), Ok(Duration::from_millis(1500)));
        assert_eq!(duration("2h"), Ok(Duration::from_secs(7200)));
        assert_eq!(duration("3"), Ok(Duration::from_secs(3)));
        for wrong in ["", "fast", "-1s", "5 weeks", "900h", "1.2.3s"] {
            assert!(duration(wrong).is_err(), "{wrong}");
        }
        assert_eq!(size("10k"), Ok(10_240));
        assert_eq!(size("2M"), Ok(2 << 20));
        for wrong in ["", "k", "1g", "1.5k", "99999999999999999999", "18446744073709551615k"] {
            assert!(size(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_dice_is_fair_and_can_be_thrown_again() {
        // The first numbers of SplitMix64 from the seed 1234567, as its author publishes them.
        let mut known = Dice::new(1_234_567);
        assert_eq!([known.throw(), known.throw()], [6_457_827_717_110_365_317, 3_203_168_211_198_807_973]);
        let mut first = [0_u32; 4];
        let mut dice = Dice::new(7);
        for _ in 0..8000 {
            let mut order = [0, 1, 2, 3];
            dice.shuffle(&mut order);
            first[order[0]] += 1;
        }
        assert!(first.iter().all(|times| (1800..2200).contains(times)), "{first:?}");
    }

    #[test]
    fn the_median_is_in_the_middle() {
        assert_eq!(median(&[]), None);
        assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(median(&[4.0, 1.0, 2.0, 3.0]), Some(2.5));
    }
}
