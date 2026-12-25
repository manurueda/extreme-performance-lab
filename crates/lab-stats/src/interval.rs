//! How sure we are of a number.

use crate::rng::Rng;
use serde::{Deserialize, Serialize};

/// A number, and between which two it is with some confidence.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Interval {
    /// The best that we can say.
    pub estimate: f64,
    /// Where it begins.
    pub low: f64,
    /// Where it ends.
    pub high: f64,
    /// How sure it is, such as 0.95.
    pub confidence: f64,
    /// How it was worked out.
    pub method: Method,
}

/// How an interval was worked out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    /// Bootstrap, with the percentiles of what was drawn.
    Percentile,
    /// Bootstrap, corrected for bias and for a spread that changes with the value.
    Bca,
    /// Wilson, for a rate.
    Wilson,
    /// Newcombe, for the difference of two rates.
    Newcombe,
}

impl Interval {
    /// The same with every number changed, by something that only goes up or only goes down.
    pub fn map(self, change: impl Fn(f64) -> f64) -> Self {
        let (one, two) = (change(self.low), change(self.high));
        Self { estimate: change(self.estimate), low: one.min(two), high: one.max(two), ..self }
    }

    /// Whether a number is inside.
    pub fn contains(&self, number: f64) -> bool {
        self.low <= number && number <= self.high
    }
}

/// How to draw again from what we have, to see how much a number would change. The same seed gives the same interval.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bootstrap {
    /// How many times to draw.
    pub resamples: u32,
    /// How sure the interval is, such as 0.95.
    pub confidence: f64,
    /// What it draws from.
    pub seed: u64,
}

impl Default for Bootstrap {
    fn default() -> Self {
        Self { resamples: 10_000, confidence: 0.95, seed: 1 }
    }
}

impl Bootstrap {
    /// With another confidence.
    pub fn with_confidence(self, confidence: f64) -> Self {
        Self { confidence, ..self }
    }

    /// The interval between two percentiles of what is drawn. It works for anything, medians too.
    ///
    /// `units` is how many things are drawn, with repetition: blocks if there are blocks, and if not, samples. The
    /// statistic gets which ones came out, by their place, and says nothing if it cannot be worked out with those.
    ///
    /// There is no interval with fewer than two units, or if the statistic fails with more than a tenth of what is
    /// drawn: what is left would be a choice of the good ones.
    pub fn percentile(&self, units: usize, statistic: impl FnMut(&[usize]) -> Option<f64>) -> Option<Interval> {
        self.run(units, statistic, false)
    }

    /// The interval corrected for bias and acceleration (Efron, 1987). For what changes little by little with each
    /// unit, such as means and their ratios, it is closer to what it promises. If the correction cannot be worked out,
    /// it is the one of [`Bootstrap::percentile`], and its method says so.
    pub fn bca(&self, units: usize, statistic: impl FnMut(&[usize]) -> Option<f64>) -> Option<Interval> {
        self.run(units, statistic, true)
    }

    fn run(
        &self,
        units: usize,
        mut statistic: impl FnMut(&[usize]) -> Option<f64>,
        corrected: bool,
    ) -> Option<Interval> {
        if units < 2 || self.resamples == 0 || !(self.confidence > 0.0 && self.confidence < 1.0) {
            return None;
        }
        let mut statistic = |chosen: &[usize]| statistic(chosen).filter(|one| one.is_finite());
        let mut chosen: Vec<usize> = (0..units).collect();
        let estimate = statistic(&chosen)?;

        // Leaving out one unit each time says how much the number depends on each of them.
        let without: Option<Vec<f64>> = corrected
            .then(|| (0..units).map(|out| statistic(&(0..units).filter(|&one| one != out).collect::<Vec<_>>())))
            .and_then(Iterator::collect);

        let mut rng = Rng::new(self.seed);
        let mut drawn = Vec::with_capacity(self.resamples as usize);
        for _ in 0..self.resamples {
            chosen.fill_with(|| rng.below(units));
            drawn.extend(statistic(&chosen));
        }
        if drawn.len() * 10 < self.resamples as usize * 9 {
            return None;
        }
        drawn.sort_by(f64::total_cmp);

        let tail = (1.0 - self.confidence) / 2.0;
        let shares = without.and_then(|without| correction(&drawn, estimate, &without, tail));
        let method = if shares.is_some() { Method::Bca } else { Method::Percentile };
        let [low, high] = shares.unwrap_or([tail, 1.0 - tail]).map(|share| pick(&drawn, share));
        Some(Interval { estimate, low, high, confidence: self.confidence, method })
    }
}

/// Which percentiles to take so that bias and acceleration go away.
fn correction(drawn: &[f64], estimate: f64, without: &[f64], tail: f64) -> Option<[f64; 2]> {
    // What came out equal is half below and half above.
    let below = drawn.partition_point(|one| *one < estimate);
    let equal = drawn.partition_point(|one| *one <= estimate) - below;
    let share = (below as f64 + equal as f64 / 2.0) / drawn.len() as f64;
    if share <= 0.0 || share >= 1.0 {
        return None;
    }
    let bias = normal_quantile(share);
    let mean = crate::describe::mean(without);
    let squares: f64 = without.iter().map(|one| (mean - one).powi(2)).sum();
    let cubes: f64 = without.iter().map(|one| (mean - one).powi(3)).sum();
    let acceleration = if squares > 0.0 { cubes / (6.0 * squares.powf(1.5)) } else { 0.0 };
    let shares = [tail, 1.0 - tail].map(|share| {
        let z = bias + normal_quantile(share);
        let rest = 1.0 - acceleration * z;
        if rest > 0.0 { normal_cdf(bias + z / rest) } else { f64::NAN }
    });
    shares.iter().all(|share| share.is_finite()).then_some(shares)
}

/// The quantile of what is sorted already and is not empty.
fn pick(sorted: &[f64], share: f64) -> f64 {
    let place = share.clamp(0.0, 1.0) * (sorted.len() - 1) as f64;
    let below = place.floor() as usize;
    let above = (below + 1).min(sorted.len() - 1);
    sorted[below] + (sorted[above] - sorted[below]) * place.fract()
}

/// The interval of Wilson for a rate: so many good ones, of so many. It works with few, and with none or all of them
/// good. Nothing if there are none at all.
pub fn wilson(good: u64, all: u64, confidence: f64) -> Option<Interval> {
    if all == 0 || good > all || !(confidence > 0.0 && confidence < 1.0) {
        return None;
    }
    let (n, rate) = (all as f64, good as f64 / all as f64);
    let z = z_of(confidence);
    let middle = rate + z * z / (2.0 * n);
    let half = z * (rate * (1.0 - rate) / n + z * z / (4.0 * n * n)).sqrt();
    let rest = 1.0 + z * z / n;
    // Rounding leaves a hair where there is a 0 or a 1.
    let low = if good == 0 { 0.0 } else { (middle - half) / rest };
    let high = if good == all { 1.0 } else { (middle + half) / rest };
    Some(Interval { estimate: rate, low, high, confidence, method: Method::Wilson })
}

/// The interval of Newcombe for the difference between two rates, the first one minus the second one: his method 10,
/// which puts together those of Wilson. Each rate is so many good ones, of so many.
pub fn newcombe(first: (u64, u64), second: (u64, u64), confidence: f64) -> Option<Interval> {
    let one = wilson(first.0, first.1, confidence)?;
    let two = wilson(second.0, second.1, confidence)?;
    let estimate = one.estimate - two.estimate;
    let low = estimate - (one.estimate - one.low).hypot(two.high - two.estimate);
    let high = estimate + (one.high - one.estimate).hypot(two.estimate - two.low);
    Some(Interval { estimate, low, high, confidence, method: Method::Newcombe })
}

/// How many standard deviations an interval of this confidence goes to each side: 1.96 for 0.95.
pub fn z_of(confidence: f64) -> f64 {
    normal_quantile(0.5 + confidence / 2.0)
}

/// How sure each of several intervals has to be, so that all of them together are as sure as this (Bonferroni). For
/// whoever compares many arms with one baseline: of twenty that do nothing, one looks good at 95%.
pub fn shared_confidence(confidence: f64, comparisons: usize) -> f64 {
    1.0 - (1.0 - confidence) / comparisons.max(1) as f64
}

/// How much of a normal distribution is below this.
pub fn normal_cdf(z: f64) -> f64 {
    if z.is_nan() {
        return z;
    }
    let density = (-z * z / 2.0).exp() / (2.0 * std::f64::consts::PI).sqrt();
    if z.abs() > 4.0 {
        // The tail, as a continued fraction. Here the series below would lose its digits.
        let fraction = (1..=60).rev().fold(z.abs(), |rest, step| z.abs() + f64::from(step) / rest);
        let tail = density / fraction;
        return if z < 0.0 { tail } else { 1.0 - tail };
    }
    let (mut term, mut sum, mut step) = (z, z, 1.0);
    while term.abs() > 1e-17 * sum.abs() {
        step += 2.0;
        term *= z * z / step;
        sum += term;
    }
    0.5 + density * sum
}

/// The place in a normal distribution with this much below it.
pub fn normal_quantile(share: f64) -> f64 {
    if share <= 0.0 || share >= 1.0 {
        return if share == 0.0 {
            f64::NEG_INFINITY
        } else if share == 1.0 {
            f64::INFINITY
        } else {
            f64::NAN
        };
    }
    // By halves: it is always right, and nobody asks for it many times.
    let (mut low, mut high) = (-40.0, 40.0);
    for _ in 0..100 {
        let middle = (low + high) / 2.0;
        if normal_cdf(middle) < share { low = middle } else { high = middle }
    }
    (low + high) / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::describe::{mean, median_interval};
    use crate::rng::Rng;
    use proptest::prelude::*;

    fn near(one: f64, other: f64, by: f64) {
        assert!((one - other).abs() <= by, "{one} is not {other}");
    }

    #[test]
    fn the_normal_distribution_is_the_one_of_the_tables() {
        near(normal_quantile(0.975), 1.959_963_984_540_054, 1e-12);
        near(normal_quantile(0.8), 0.841_621_233_572_914, 1e-12);
        near(normal_quantile(1e-6), -4.753_424_308_822_9, 1e-9);
        near(normal_cdf(1.0), 0.841_344_746_068_543, 1e-14);
        near(normal_cdf(-5.0) / 2.866_515_718_791_939e-7, 1.0, 1e-9);
        near(normal_cdf(4.0), 0.999_968_328_758_167, 1e-14);
        assert_eq!((normal_cdf(0.0), normal_quantile(0.0)), (0.5, f64::NEG_INFINITY));
        assert!(normal_quantile(1.5).is_nan());
    }

    #[test]
    fn wilson_is_as_published() {
        // Newcombe, Statistics in Medicine 17:857 (1998), table I, method 3.
        for (good, all, low, high) in
            [(81, 263, 0.2553, 0.3662), (15, 148, 0.0624, 0.1605), (0, 20, 0.0, 0.1611), (1, 29, 0.0061, 0.1718)]
        {
            let interval = wilson(good, all, 0.95).unwrap();
            near(interval.low, low, 5e-5);
            near(interval.high, high, 5e-5);
        }
        assert_eq!(wilson(5, 5, 0.95).unwrap().high, 1.0);
        assert_eq!((wilson(0, 0, 0.95), wilson(2, 1, 0.95), wilson(1, 2, 1.0)), (None, None, None));
    }

    #[test]
    fn newcombe_is_as_published() {
        // Newcombe, Statistics in Medicine 17:873 (1998), table II, method 10.
        for (first, second, low, high) in [
            ((56, 70), (48, 80), 0.0524, 0.3339),
            ((9, 10), (3, 10), 0.1705, 0.8090),
            ((10, 10), (0, 20), 0.6791, 1.0),
            ((10, 10), (0, 10), 0.6075, 1.0),
        ] {
            let interval = newcombe(first, second, 0.95).unwrap();
            near(interval.low, low, 5e-5);
            near(interval.high, high, 5e-5);
        }
    }

    /// Samples that look like times: normal in the logarithm.
    fn times(rng: &mut Rng, n: usize) -> Vec<f64> {
        (0..n).map(|_| normal_quantile(rng.unit().max(1e-12)).exp()).collect()
    }

    fn mean_of(samples: &[f64], bootstrap: &Bootstrap, corrected: bool) -> Interval {
        let statistic =
            |chosen: &[usize]| Some(chosen.iter().map(|&one| samples[one]).sum::<f64>() / chosen.len() as f64);
        let made = if corrected {
            bootstrap.bca(samples.len(), statistic)
        } else {
            bootstrap.percentile(samples.len(), statistic)
        };
        made.unwrap()
    }

    #[test]
    fn an_interval_holds_the_truth_about_as_often_as_it_says() {
        let mut rng = Rng::new(11);
        let bootstrap = Bootstrap { resamples: 400, confidence: 0.9, seed: 5 };
        let (mut of_median, mut of_mean) = (0, 0);
        for _ in 0..400 {
            let samples = times(&mut rng, 40);
            of_median += u32::from(median_interval(&samples, None, &bootstrap).unwrap().contains(1.0));
            of_mean += u32::from(mean_of(&samples, &bootstrap, true).contains(0.5_f64.exp()));
        }
        // 360 is what it promises. The mean of something with such a tail falls short, as everybody knows.
        assert!((335..=385).contains(&of_median), "{of_median}");
        assert!((310..=385).contains(&of_mean), "{of_mean}");
    }

    #[test]
    fn the_correction_moves_towards_the_tail() {
        let samples = times(&mut Rng::new(4), 30);
        let bootstrap = Bootstrap::default();
        let (plain, corrected) = (mean_of(&samples, &bootstrap, false), mean_of(&samples, &bootstrap, true));
        assert_eq!((plain.method, corrected.method), (Method::Percentile, Method::Bca));
        assert_eq!(plain.estimate, corrected.estimate);
        assert!(corrected.low > plain.low && corrected.high > plain.high, "{plain:?} {corrected:?}");
        assert_eq!(mean_of(&samples, &bootstrap, true), corrected);
        // If all of them are equal there is nothing to correct, and nothing to doubt.
        let same = mean_of(&[2.0; 6], &bootstrap, true);
        assert_eq!((same.low, same.high), (2.0, 2.0));
    }

    #[test]
    fn blocks_are_taken_whole() {
        // Five blocks that differ much, with eight equal samples each. They are 5 things that happened, and not 40.
        let mut samples = Vec::new();
        let mut blocks = Vec::new();
        for (block, value) in [1.0, 2.0, 3.0, 4.0, 5.0].into_iter().enumerate() {
            samples.extend([value; 8]);
            blocks.extend([block as u32; 8]);
        }
        let bootstrap = Bootstrap::default();
        let whole = median_interval(&samples, Some(&blocks), &bootstrap).unwrap();
        let apart = median_interval(&samples, None, &bootstrap).unwrap();
        assert!(whole.high - whole.low > apart.high - apart.low, "{whole:?} {apart:?}");
        assert_eq!(median_interval(&samples, Some(&[1]), &bootstrap), None);
        assert_eq!(median_interval(&samples, Some(&[1; 40]), &bootstrap), None);
        // And four are too few to say how sure anybody is.
        assert_eq!(median_interval(&samples[..32], Some(&blocks[..32]), &bootstrap), None);
    }

    #[test]
    fn what_can_hardly_be_worked_out_has_no_interval() {
        let bootstrap = Bootstrap::default();
        assert_eq!(bootstrap.percentile(4, |chosen| (chosen[0] != 3).then_some(1.0)), None);
        assert_eq!(bootstrap.percentile(1, |_| Some(1.0)), None);
        assert_eq!(bootstrap.percentile(3, |_| Some(f64::NAN)), None);
    }

    #[test]
    fn twenty_comparisons_share_one_doubt() {
        near(shared_confidence(0.95, 20), 0.9975, 1e-12);
        assert_eq!(shared_confidence(0.95, 0), shared_confidence(0.95, 1));
    }

    proptest! {
        #[test]
        fn intervals_are_in_order(samples in prop::collection::vec(0.1..1e4_f64, 2..20), seed: u64) {
            let bootstrap = Bootstrap { resamples: 200, confidence: 0.9, seed };
            let interval = mean_of(&samples, &bootstrap, true);
            prop_assert!(interval.low <= interval.high);
            prop_assert!((interval.estimate - mean(&samples)).abs() < 1e-6);
        }

        #[test]
        fn a_rate_is_inside_its_interval(all in 1..500_u64, part in 0.0..=1.0_f64) {
            let good = (all as f64 * part) as u64;
            let interval = wilson(good, all, 0.95).unwrap();
            prop_assert!(0.0 <= interval.low && interval.low <= interval.estimate + 1e-12);
            prop_assert!(interval.estimate <= interval.high + 1e-12 && interval.high <= 1.0);
        }
    }
}
