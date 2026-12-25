//! What some samples look like.
//!
//! Times have long tails, so the middle is the median, and how spread they are is the interquartile range or the
//! median absolute deviation. The mean and the standard deviation are there for whoever needs them.

use crate::decide::FEWEST_BLOCKS;
use crate::interval::{Bootstrap, Interval};
use lab_core::Observed;
use serde::{Deserialize, Serialize};

/// What some samples look like.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    /// How many there are.
    pub n: usize,
    /// The smallest.
    pub min: f64,
    /// The largest.
    pub max: f64,
    /// All of them, divided by how many there are.
    pub mean: f64,
    /// The one in the middle.
    pub median: f64,
    /// The standard deviation of what they were taken from. Nothing with only one sample.
    pub sd: Option<f64>,
    /// The median absolute deviation: how far the one in the middle is from the median. As it is, not scaled to look
    /// like a standard deviation, for which one multiplies it by 1.4826.
    pub mad: f64,
    /// The interquartile range: from the first quarter to the last one.
    pub iqr: f64,
    /// Where the first quarter ends and where the last one begins.
    pub quartiles: [f64; 2],
    /// Only with 20 samples or more.
    pub p95: Observed<f64>,
    /// Only with 100 samples or more.
    pub p99: Observed<f64>,
    /// Which ones are far from the rest, by their place in the samples. They are in all the numbers above: a slow run
    /// is a run. This is to go and look at what happened.
    pub outliers: Vec<usize>,
}

impl Summary {
    /// Describes them. Nothing if there are none, or if one of them is not a number.
    pub fn of(samples: &[f64]) -> Option<Self> {
        let sorted = sorted(samples)?;
        let n = sorted.len();
        let mean = mean(samples);
        let median = at(&sorted, 0.5);
        let quartiles = [at(&sorted, 0.25), at(&sorted, 0.75)];
        let sd = (n > 1).then(|| {
            let squares: f64 = samples.iter().map(|one| (one - mean).powi(2)).sum();
            (squares / (n - 1) as f64).sqrt()
        });
        Some(Self {
            n,
            min: sorted[0],
            max: sorted[n - 1],
            mean,
            median,
            sd,
            mad: mad(samples, median),
            iqr: quartiles[1] - quartiles[0],
            quartiles,
            p95: percentile(samples, 0.95),
            p99: percentile(samples, 0.99),
            outliers: outliers(samples),
        })
    }
}

/// The samples from the smallest to the largest. Nothing if there are none, or if one of them is not a number.
fn sorted(samples: &[f64]) -> Option<Vec<f64>> {
    if samples.is_empty() || samples.iter().any(|one| !one.is_finite()) {
        return None;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    Some(sorted)
}

/// The quantile of what is sorted already and is not empty: in a straight line between the two nearest samples, as R
/// does by default (type 7).
fn at(sorted: &[f64], share: f64) -> f64 {
    let place = share * (sorted.len() - 1) as f64;
    let (below, rest) = (place.floor() as usize, place.fract());
    let above = (below + 1).min(sorted.len() - 1);
    sorted[below] + (sorted[above] - sorted[below]) * rest
}

/// The mean. Not a number if there are no samples.
pub fn mean(samples: &[f64]) -> f64 {
    samples.iter().sum::<f64>() / samples.len() as f64
}

/// The one in the middle. Nothing if there are none, or if one of them is not a number.
pub fn median(samples: &[f64]) -> Option<f64> {
    quantile(samples, 0.5)
}

/// The value that this share of the samples does not pass, from 0 to 1, however few they are. To publish a percentile
/// use [`percentile`], which refuses when it would only be the largest one.
pub fn quantile(samples: &[f64], share: f64) -> Option<f64> {
    (0.0..=1.0).contains(&share).then(|| sorted(samples)).flatten().map(|sorted| at(&sorted, share))
}

/// How many samples a percentile needs, so that at least one is beyond it: 20 for p95 and 100 for p99.
pub fn samples_needed(share: f64) -> usize {
    let beyond = share.min(1.0 - share);
    // 1 / (1 - 0.9) is a hair over 10.
    if beyond > 0.0 { (1.0 / beyond - 1e-9).ceil() as usize } else { usize::MAX }
}

/// A percentile that can be published, as a share: 0.95 for p95. With too few samples it is unknown, and says so.
pub fn percentile(samples: &[f64], share: f64) -> Observed<f64> {
    if !(share > 0.0 && share < 1.0) {
        return Observed::unknown(format!("there is no percentile {}", share * 100.0));
    }
    let needed = samples_needed(share);
    if samples.len() < needed {
        let name = (share * 100_000.0).round() / 1000.0;
        return Observed::unknown(format!("p{name} needs {needed} samples, and there are {}", samples.len()));
    }
    Observed::from_option(quantile(samples, share), "one of the samples is not a number")
}

/// The median of how far each one is from the middle.
fn mad(samples: &[f64], middle: f64) -> f64 {
    let far: Vec<_> = samples.iter().map(|one| (one - middle).abs()).collect();
    median(&far).unwrap_or(0.0)
}

/// Which samples are far from the rest, by their place: those with a modified z-score over 3.5 (Iglewicz and Hoaglin).
/// If more than half of them are equal, the mean of the distances takes the place of their median.
pub fn outliers(samples: &[f64]) -> Vec<usize> {
    let Some(middle) = median(samples) else { return Vec::new() };
    let mut spread = 1.4826 * mad(samples, middle);
    if spread == 0.0 {
        let far: Vec<_> = samples.iter().map(|one| (one - middle).abs()).collect();
        spread = 1.2533 * mean(&far);
    }
    let is_far = |one: f64| spread > 0.0 && (one - middle).abs() > 3.5 * spread;
    (0..samples.len()).filter(|&place| is_far(samples[place])).collect()
}

/// The median with its interval. `blocks` says which block each sample was in: those of one block are taken together,
/// because what happened to one happened to the others. Without blocks each sample is by itself.
///
/// Nothing with fewer than [`FEWEST_BLOCKS`]. All that a few can say is which is the smallest and which the largest, and
/// the median is between those of two only half of the times, and between those of three in three of four.
pub fn median_interval(samples: &[f64], blocks: Option<&[u32]>, bootstrap: &Bootstrap) -> Option<Interval> {
    median(samples)?;
    let groups = match blocks {
        Some(blocks) => {
            if blocks.len() != samples.len() {
                return None;
            }
            let mut groups = std::collections::BTreeMap::<u32, Vec<f64>>::new();
            for (block, sample) in blocks.iter().zip(samples) {
                groups.entry(*block).or_default().push(*sample);
            }
            groups.into_values().collect()
        }
        None => samples.iter().map(|one| vec![*one]).collect::<Vec<_>>(),
    };
    if groups.len() < FEWEST_BLOCKS {
        return None;
    }
    // The jackknife does not work for a median, so this is not the corrected one.
    bootstrap.percentile(groups.len(), |chosen| {
        let drawn: Vec<f64> = chosen.iter().flat_map(|&group| &groups[group]).copied().collect();
        median(&drawn)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn a_known_answer() {
        let summary = Summary::of(&[2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0]).unwrap();
        assert_eq!((summary.n, summary.min, summary.max), (8, 2.0, 9.0));
        assert_eq!((summary.mean, summary.median), (5.0, 4.5));
        assert!((summary.sd.unwrap() - (32.0_f64 / 7.0).sqrt()).abs() < 1e-12);
        // quantile(c(2,4,4,4,5,5,7,9), c(.25,.75)) in R is 4 and 5.5.
        assert_eq!(summary.quartiles, [4.0, 5.5]);
        assert_eq!((summary.iqr, summary.mad), (1.5, 0.5));
        assert_eq!(Summary::of(&[3.0]).unwrap().sd, None);
        assert_eq!(Summary::of(&[]), None);
        assert_eq!(Summary::of(&[1.0, f64::NAN]), None);
    }

    #[test]
    fn a_percentile_with_too_few_samples_is_unknown() {
        let samples: Vec<_> = (1..=100).map(f64::from).collect();
        assert_eq!([0.5, 0.9, 0.95, 0.99, 0.999, 0.05].map(samples_needed), [2, 10, 20, 100, 1000, 20]);
        assert_eq!(percentile(&samples[..19], 0.95), Observed::unknown("p95 needs 20 samples, and there are 19"));
        assert!((percentile(&samples[..20], 0.95).value().unwrap() - 19.05).abs() < 1e-9);
        assert!(!percentile(&samples[..99], 0.99).is_known());
        assert!(percentile(&samples, 0.99).is_known());
        assert!(!percentile(&samples, 1.0).is_known() && !percentile(&samples, f64::NAN).is_known());
    }

    #[test]
    fn what_is_far_is_said_and_stays() {
        let samples = [10.0, 11.0, 9.0, 10.5, 60.0, 10.2];
        let summary = Summary::of(&samples).unwrap();
        assert_eq!(summary.outliers, [4]);
        assert_eq!((summary.n, summary.max), (6, 60.0));
        assert_eq!(outliers(&[5.0, 5.0, 5.0, 5.0, 5.0, 5.0, 9.0]), [6]);
        assert_eq!(outliers(&[5.0; 4]), [0_usize; 0]);
    }

    proptest! {
        #[test]
        fn quantiles_go_up_and_stay_inside(
            samples in prop::collection::vec(-1e6..1e6_f64, 1..60), one in 0.0..=1.0_f64, two in 0.0..=1.0_f64,
        ) {
            let (low, high) = (one.min(two), one.max(two));
            let (at_low, at_high) = (quantile(&samples, low).unwrap(), quantile(&samples, high).unwrap());
            let summary = Summary::of(&samples).unwrap();
            prop_assert!(at_low <= at_high + 1e-9);
            prop_assert!(summary.min <= at_low + 1e-9 && at_high <= summary.max + 1e-9);
        }
    }
}
