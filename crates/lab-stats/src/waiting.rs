//! What the wait for the first event is made of, guessed from many requests.
//!
//! Nobody outside of the provider sees its queue. But a request with more tokens that the cache does not have waits
//! longer, because the model has to read them, and the network and the queue do not care how many there are. So a line
//! through many requests has a slope, which is the reading, and a beginning, which is all the rest. Below that rest
//! there is at least one round trip of the network, which can be measured.
//!
//! It is an estimate about many requests, and never a phase of one: a single request has one time and three unknowns.

use crate::describe::{mean, quantile};
use crate::interval::{Bootstrap, Interval};
use lab_core::Observed;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The fewest requests for a line.
pub const REQUESTS: usize = 30;

/// How many more tokens the large ones need to have than the small ones, and how many times as many. It is from the
/// tenth to the ninetieth of each hundred.
pub const SPREAD: f64 = 1000.0;
const TIMES: f64 = 2.0;

/// With this many runs or more, whole runs are drawn: the requests of one are not independent.
const RUNS: usize = 5;

/// How much the slope may change when one request is left out.
const ONE: f64 = 0.25;

/// How well the cached tokens may follow the others, as a correlation, before nobody can tell them apart.
const TOGETHER: f64 = 0.9;

/// How long one request waited, and what was in front of the model. All of them have to be of the same model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Request {
    /// Which run it was in, by any number.
    pub run: usize,
    /// The tokens that did not come from the cache.
    pub uncached: f64,
    /// Those that did.
    pub cached: f64,
    /// From sending it to the first event of its answer, in milliseconds.
    pub first_ms: f64,
}

/// What the line says. The estimates are only there if nothing in `reasons` is against them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Waiting {
    /// How many requests there are.
    pub requests: usize,
    /// Of how many runs.
    pub runs: usize,
    /// The mean time to the first event, in milliseconds. This one is measured.
    pub mean_ms: Option<f64>,
    /// The mean of the tokens that did not come from the cache.
    pub mean_uncached: Option<f64>,
    /// Those tokens, in the tenth and in the ninetieth of each hundred requests.
    pub uncached: Option<[f64; 2]>,
    /// How many milliseconds more for each thousand tokens that the cache does not have.
    pub read_ms_per_1k: Observed<Interval>,
    /// What is left with nothing to read, in milliseconds: network, queue and whatever does not depend on the size.
    pub fixed_ms: Observed<Interval>,
    /// How much of the differences between requests the line explains, from 0 to 1.
    pub explained: Option<f64>,
    /// What makes it not valid. Empty if nothing does.
    pub reasons: Vec<String>,
    /// What whoever reads it has to know.
    pub notes: Vec<String>,
}

/// How it is worked out, in words.
const METHOD: &str = "least squares: time to the first event against the tokens that the cache does not have";

/// The sums that a line needs.
#[derive(Debug, Clone, Copy, Default)]
struct Sums {
    n: f64,
    x: f64,
    y: f64,
    xx: f64,
    xy: f64,
    yy: f64,
}

impl Sums {
    fn of(x: f64, y: f64) -> Self {
        Self { n: 1.0, x, y, xx: x * x, xy: x * y, yy: y * y }
    }

    /// With `times` = -1 it takes the other one out.
    fn plus(self, other: &Self, times: f64) -> Self {
        Self {
            n: self.n + times * other.n,
            x: self.x + times * other.x,
            y: self.y + times * other.y,
            xx: self.xx + times * other.xx,
            xy: self.xy + times * other.xy,
            yy: self.yy + times * other.yy,
        }
    }

    /// The three sums of squares around the means.
    fn squares(&self) -> [f64; 3] {
        [self.xx - self.x * self.x / self.n, self.xy - self.x * self.y / self.n, self.yy - self.y * self.y / self.n]
    }

    /// Where the line begins and how much it goes up, if the sizes are not all the same.
    fn line(&self) -> Option<(f64, f64)> {
        let [xx, xy, _] = self.squares();
        // What rounding leaves of sizes that are all the same is not a spread.
        if self.n < 2.0 || xx <= 1e-9 * self.xx {
            return None;
        }
        let slope = xy / xx;
        Some(((self.y - slope * self.x) / self.n, slope))
    }

    /// The square of the correlation.
    fn explained(&self) -> Option<f64> {
        let [xx, xy, yy] = self.squares();
        (xx > 0.0 && yy > 0.0).then(|| (xy * xy / (xx * yy)).clamp(0.0, 1.0))
    }
}

fn spread(samples: &[f64]) -> Option<[f64; 2]> {
    Some([quantile(samples, 0.1)?, quantile(samples, 0.9)?])
}

/// Draws the line. What is not a number, or is less than nothing, does not count as a request.
pub fn waiting(requests: &[Request], bootstrap: &Bootstrap) -> Waiting {
    let good = |one: &&Request| [one.uncached, one.cached, one.first_ms].iter().all(|n| n.is_finite() && *n >= 0.0);
    let requests: Vec<Request> = requests.iter().filter(good).copied().collect();
    let column = |pick: fn(&Request) -> f64| requests.iter().map(pick).collect::<Vec<f64>>();
    let (sizes, times) = (column(|one| one.uncached), column(|one| one.first_ms));
    let mut by_run = BTreeMap::<usize, Sums>::new();
    // In thousands of tokens and in seconds, so that no square is so large that the rest loses its digits.
    let sums: Vec<Sums> = requests.iter().map(|one| Sums::of(one.uncached / 1e3, one.first_ms / 1e3)).collect();
    for (one, sum) in requests.iter().zip(&sums) {
        let of_run = by_run.entry(one.run).or_default();
        *of_run = of_run.plus(sum, 1.0);
    }
    let runs = by_run.len();
    let some = !requests.is_empty();
    let mut found = Waiting {
        requests: requests.len(),
        runs,
        mean_ms: some.then(|| mean(&times)),
        mean_uncached: some.then(|| mean(&sizes)),
        uncached: spread(&sizes),
        read_ms_per_1k: Observed::unknown(""),
        fixed_ms: Observed::unknown(""),
        explained: None,
        reasons: Vec::new(),
        notes: Vec::new(),
    };
    if requests.len() < REQUESTS {
        found.reasons.push(format!("there are {} requests, and it takes {REQUESTS}", requests.len()));
    }
    if let Some([small, large]) = found.uncached
        && (large - small < SPREAD || large < TIMES * small)
    {
        found.reasons.push(format!(
            "the sizes are too much alike: most have between {small:.0} and {large:.0} tokens that the cache does not \
             have, and without {SPREAD} more, and {TIMES} times as many, there is no slope to see"
        ));
    }
    if found.reasons.is_empty() {
        lines(&mut found, &requests, &sums, by_run.into_values().collect(), bootstrap);
    }
    if !found.reasons.is_empty() {
        let why = found.reasons.join("; ");
        found.read_ms_per_1k = Observed::unknown(why.clone());
        found.fixed_ms = Observed::unknown(why);
    }
    found
}

/// The line with its intervals, and what speaks against it.
fn lines(found: &mut Waiting, requests: &[Request], sums: &[Sums], by_run: Vec<Sums>, bootstrap: &Bootstrap) {
    let whole = by_run.iter().fold(Sums::default(), |all, one| all.plus(one, 1.0));
    let Some((_, slope)) = whole.line() else {
        found.reasons.push("all the requests have the same size".to_owned());
        return;
    };
    found.explained = whole.explained();
    let (units, drawn) = if by_run.len() >= RUNS {
        (by_run, "whole runs")
    } else {
        found.notes.push(format!(
            "They are of fewer than {RUNS} runs, so single requests were drawn as if they were independent, and the \
             intervals are narrower than they should be"
        ));
        (sums.to_vec(), "requests")
    };
    let line = |chosen: &[usize]| chosen.iter().fold(Sums::default(), |all, one| all.plus(&units[*one], 1.0)).line();
    let read = bootstrap.percentile(units.len(), |chosen| line(chosen).map(|(_, slope)| slope * 1e3));
    let fixed = bootstrap.percentile(units.len(), |chosen| line(chosen).map(|(begin, _)| begin * 1e3));
    let (Some(read), Some(fixed)) = (read, fixed) else {
        found.reasons.push("too few of the runs have requests of different sizes".to_owned());
        return;
    };
    if read.low <= 0.0 {
        found.reasons.push("it is not sure that a request with more to read waits longer".to_owned());
    }
    if fixed.estimate < 0.0 {
        found.reasons.push("the line says that a request with nothing to read waits less than nothing".to_owned());
    }
    let changes = |one: &Sums| {
        whole.plus(one, -1.0).line().is_none_or(|(_, without)| (without - slope).abs() > ONE * slope.abs())
    };
    if sums.iter().any(changes) {
        found.reasons.push(format!("one request alone changes the slope by more than {:.0}%", ONE * 100.0));
    }
    let cached: Vec<f64> = requests.iter().map(|one| one.cached).collect();
    if spread(&cached).is_some_and(|[small, large]| large - small >= SPREAD) {
        let both = requests.iter().map(|one| Sums::of(one.uncached / 1e3, one.cached / 1e3));
        let both = both.fold(Sums::default(), |all, one| all.plus(&one, 1.0));
        if both.explained().is_some_and(|share| share.sqrt() > TOGETHER) {
            found.reasons.push(
                "requests with more tokens to read also have more, or fewer, from the cache, so nobody can tell which \
                 of the two they waited for"
                    .to_owned(),
            );
        }
    }
    let method = format!("{METHOD}; bootstrap of {drawn}");
    found.read_ms_per_1k = Observed::estimated(read, method.clone());
    found.fixed_ms = Observed::estimated(fixed, method);
}

impl Waiting {
    /// How fast the model reads what the cache does not have, in tokens for each second.
    pub fn read_tps(&self) -> Observed<Interval> {
        self.read_ms_per_1k.clone().map(|read| read.map(|ms| 1e6 / ms))
    }

    /// What reading was of the mean time to the first event, in milliseconds.
    pub fn reading_ms(&self) -> Observed<Interval> {
        let thousands = self.mean_uncached.unwrap_or(0.0) / 1e3;
        self.read_ms_per_1k.clone().map(|read| read.map(|ms| ms * thousands))
    }

    /// What is left without the network: the queue of the provider, and everything else that does not depend on the
    /// size. `floor` is the least that the network takes, so this is the most that there is for the rest, and nobody
    /// can say how much of it is the queue.
    pub fn rest_ms(&self, floor: &Interval) -> Observed<Interval> {
        match &self.fixed_ms {
            Observed::Unknown(why) => Observed::unknown(why.clone()),
            Observed::Known(fixed) | Observed::Estimated { value: fixed, .. } if fixed.estimate < floor.estimate => {
                Observed::unknown("the network alone takes longer than what is left, so they are not of the same way")
            }
            Observed::Known(fixed) | Observed::Estimated { value: fixed, .. } => Observed::estimated(
                Interval {
                    estimate: fixed.estimate - floor.estimate,
                    // The ends that are farthest from each other: it is never narrower than it should be.
                    low: (fixed.low - floor.high).max(0.0),
                    high: fixed.high - floor.low,
                    ..*fixed
                },
                "what does not depend on the size, without one round trip of the network",
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;
    use proptest::prelude::*;

    fn quick() -> Bootstrap {
        Bootstrap { resamples: 1000, ..Bootstrap::default() }
    }

    /// Requests of `runs` runs that wait 300 ms, a queue that is 200 ms in the mean and sometimes long, and 0.1 ms for
    /// each token: 10,000 tokens in a second.
    fn invented(seed: u64, runs: usize, each: usize) -> Vec<Request> {
        let mut rng = Rng::new(seed);
        let mut all = Vec::new();
        for run in 0..runs {
            for _ in 0..each {
                let uncached = 200.0 + 20_000.0 * rng.unit().powi(2);
                let cached = 50_000.0 * rng.unit();
                let queue = -200.0 * (1.0 - rng.unit()).ln();
                all.push(Request { run, uncached, cached, first_ms: 300.0 + queue + 0.1 * uncached });
            }
        }
        all
    }

    fn value(one: &Observed<Interval>) -> Interval {
        assert!(!one.is_known(), "it is never a measurement");
        *one.value().unwrap_or_else(|| panic!("{one:?}"))
    }

    fn reason(requests: &[Request]) -> String {
        let found = waiting(requests, &quick());
        assert!(found.read_ms_per_1k.value().is_none() && found.fixed_ms.value().is_none(), "{found:?}");
        assert!(found.read_tps().value().is_none() && found.reading_ms().value().is_none());
        found.reasons.join("; ")
    }

    #[test]
    fn a_line_without_noise_comes_back() {
        let line = |n: usize| Request {
            run: n % 6,
            uncached: 500.0 * (n % 13) as f64,
            cached: 7000.0 * (n % 5) as f64,
            first_ms: 450.0 + 0.05 * 500.0 * (n % 13) as f64,
        };
        let found = waiting(&(0..65).map(line).collect::<Vec<_>>(), &quick());
        assert_eq!(found.reasons, Vec::<String>::new());
        assert_eq!((found.requests, found.runs), (65, 6));
        for (name, one, right) in [
            ("read", value(&found.read_ms_per_1k), 50.0),
            ("fixed", value(&found.fixed_ms), 450.0),
            ("speed", value(&found.read_tps()), 20_000.0),
            ("reading", value(&found.reading_ms()), 150.0),
        ] {
            let near = |n: f64| (n - right).abs() < 1e-6 * right;
            assert!(near(one.estimate) && near(one.low) && near(one.high), "{name}: {one:?}");
        }
        assert!((found.mean_ms.unwrap() - 600.0).abs() < 1e-9 && found.explained.unwrap() > 0.999_999);
    }

    #[test]
    fn the_parts_come_back_from_a_queue_that_changes() {
        let found = waiting(&invented(1, 20, 30), &Bootstrap::default());
        assert_eq!((found.reasons.len(), found.notes.len()), (0, 0), "{found:?}");
        assert!(value(&found.read_ms_per_1k).contains(100.0), "{found:?}");
        assert!(value(&found.read_tps()).contains(10_000.0));
        // The mean of the queue is in there, and not only its middle.
        let fixed = value(&found.fixed_ms);
        assert!(fixed.contains(500.0) && fixed.high - fixed.low < 80.0, "{fixed:?}");
        // The parts are those of the mean.
        let both = value(&found.reading_ms()).estimate + fixed.estimate;
        assert!((both - found.mean_ms.unwrap()).abs() < 1e-6);
        // Without 80 ms of network, 420 are left, and the interval is not narrower.
        let floor = Interval { estimate: 80.0, low: 78.0, high: 85.0, ..fixed };
        let rest = value(&found.rest_ms(&floor));
        assert!(rest.contains(420.0) && rest.high - rest.low > fixed.high - fixed.low, "{rest:?}");
        assert!(found.rest_ms(&Interval { estimate: 9000.0, ..floor }).value().is_none());
    }

    #[test]
    fn the_interval_has_the_right_answer_as_often_as_it_says() {
        let bootstrap = Bootstrap { resamples: 400, ..Bootstrap::default() };
        let all = 200;
        let (mut read, mut fixed) = (0, 0);
        for seed in 0..all {
            let found = waiting(&invented(seed, 20, 10), &bootstrap);
            read += u64::from(found.read_ms_per_1k.value().is_some_and(|one| one.contains(100.0)));
            fixed += u64::from(found.fixed_ms.value().is_some_and(|one| one.contains(500.0)));
        }
        // It says 95%. With 20 runs it is a little less, and with 200 tries nobody can ask for more digits.
        assert!(read * 100 >= all * 87 && fixed * 100 >= all * 87, "{read} and {fixed} of {all}");
    }

    #[test]
    fn what_makes_it_not_valid_is_said() {
        let good = invented(3, 10, 10);
        assert!(reason(&good[..29]).contains("there are 29 requests"));
        assert!(reason(&[]).contains("there are 0 requests"));
        let alike: Vec<_> = good.iter().map(|one| Request { uncached: 5000.0 + one.cached / 100.0, ..*one }).collect();
        assert!(reason(&alike).contains("too much alike"));
        // Large, but all of them nearly as large.
        let huge: Vec<_> = good.iter().map(|one| Request { uncached: 90_000.0 + one.cached / 10.0, ..*one }).collect();
        assert!(reason(&huge).contains("too much alike"));
        // The time has nothing to do with the size.
        let flat: Vec<_> = good.iter().map(|one| Request { first_ms: one.cached / 100.0, ..*one }).collect();
        assert!(reason(&flat).contains("not sure"), "{}", reason(&flat));
        let below: Vec<_> =
            good.iter().map(|one| Request { first_ms: (one.uncached - 3000.0).max(0.0), ..*one }).collect();
        assert!(reason(&below).contains("less than nothing"));
        let mut one = good.clone();
        one.push(Request { run: 3, uncached: 150_000.0, cached: 0.0, first_ms: 90_000.0 });
        assert!(reason(&one).contains("one request alone"));
        let together: Vec<_> = good.iter().map(|one| Request { cached: 3.0 * one.uncached + 10.0, ..*one }).collect();
        assert!(reason(&together).contains("which of the two"), "{}", reason(&together));
    }

    #[test]
    fn requests_of_few_runs_are_said_and_broken_ones_do_not_count() {
        let mut all = invented(4, 2, 100);
        all.push(Request { run: 0, uncached: f64::NAN, cached: 0.0, first_ms: 1.0 });
        all.push(Request { run: 9, uncached: 1.0, cached: 0.0, first_ms: -1.0 });
        let found = waiting(&all, &quick());
        assert_eq!((found.requests, found.runs, found.notes.len()), (200, 2, 1));
        assert!(
            matches!(&found.fixed_ms, Observed::Estimated { method, .. } if method.contains("bootstrap of requests"))
        );
        // Runs that differ as a whole make it less sure than their requests say.
        let shifted = |runs: usize| -> Vec<Request> {
            let all = invented(5, 12, 20).into_iter();
            all.map(|one| Request { first_ms: one.first_ms + 400.0 * (one.run % 3) as f64, run: one.run % runs, ..one })
                .collect()
        };
        let width = |runs: usize| {
            let one = value(&waiting(&shifted(runs), &quick()).fixed_ms);
            one.high - one.low
        };
        assert!(width(12) > 1.5 * width(3), "{} {}", width(12), width(3));
    }

    proptest! {
        #[test]
        fn a_slower_network_only_moves_the_beginning(seed in 0_u64..1000, more in 0.0_f64..5000.0) {
            let requests = invented(seed, 8, 10);
            let later: Vec<_> = requests.iter().map(|one| Request { first_ms: one.first_ms + more, ..*one }).collect();
            let bootstrap = Bootstrap { resamples: 50, ..Bootstrap::default() };
            let (one, other) = (waiting(&requests, &bootstrap), waiting(&later, &bootstrap));
            prop_assume!(one.reasons.is_empty());
            let near = |a: f64, b: f64| (a - b).abs() < 1e-5 * (1.0 + a.abs());
            prop_assert!(near(value(&one.read_ms_per_1k).estimate, value(&other.read_ms_per_1k).estimate));
            prop_assert!(near(value(&one.fixed_ms).estimate + more, value(&other.fixed_ms).estimate));
        }
    }
}
