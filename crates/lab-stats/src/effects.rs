//! What each factor of a factorial design does, and what they do together.
//!
//! Everything is on the logarithm, because improvements multiply: an effect of 0.8 means that with that level it takes
//! 0.8 times as long, whatever the others are. If two factors do not touch each other, their interaction is 1. If it
//! is not, the improvements of both cannot be put together, and only the combination that was measured counts.

use crate::interval::{Bootstrap, Interval};
use crate::{Error, input};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// One measurement of a factorial design.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Observation {
    /// The place of the level of each factor: [`crate::design::Combination::levels`].
    pub levels: Vec<usize>,
    /// What it was measured with, such as the task. Each one counts the same.
    pub task: String,
    /// In which block.
    pub block: u32,
    /// The metric. It has to be more than 0.
    pub value: f64,
}

/// What some levels do, compared with the first level of the same factors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Effect {
    /// Which factors, and which level of each, by their places. One: a main effect. More: an interaction.
    pub of: Vec<(usize, usize)>,
    /// How many times the metric it makes, on average over all the levels of the other factors. For an interaction,
    /// how many times what the effects of its parts would make.
    pub ratio: Interval,
}

/// How many combinations of factors to look at, at most.
const MOST_COMBINATIONS: usize = 4096;

/// The main effects, and the interactions of up to `together` factors at once. `levels` says how many levels each
/// factor has. Every combination has to have been measured with every task.
pub fn effects(
    levels: &[usize],
    observations: &[Observation],
    together: usize,
    bootstrap: &Bootstrap,
) -> Result<Vec<Effect>, Error> {
    let combinations = levels.iter().try_fold(1_usize, |all, one| all.checked_mul(*one));
    let combinations = combinations
        .filter(|all| (2..=MOST_COMBINATIONS).contains(all) && levels.len() <= 12)
        .ok_or_else(|| input(format!("a factorial has from 2 to {MOST_COMBINATIONS} combinations")))?;
    if levels.iter().any(|one| *one < 2) {
        return Err(input("a factor has two levels or more"));
    }
    let blocks: BTreeSet<_> = observations.iter().map(|one| one.block).collect();
    let blocks: BTreeMap<_, _> = blocks.into_iter().zip(0..).collect();
    let tasks: BTreeSet<_> = observations.iter().map(|one| one.task.as_str()).collect();
    let tasks: BTreeMap<_, usize> = tasks.into_iter().zip(0..).collect();
    if blocks.len() < 2 {
        return Err(input("without two blocks nobody knows how much is luck"));
    }

    // For each block, the sum of the logarithms and how many there are of each combination with each task.
    let cells = combinations * tasks.len();
    let mut sums = vec![vec![(0.0_f64, 0.0_f64); cells]; blocks.len()];
    for one in observations {
        if one.levels.len() != levels.len() || one.levels.iter().zip(levels).any(|(level, all)| level >= all) {
            return Err(input(format!("there is no combination {:?}", one.levels)));
        }
        if !(one.value > 0.0 && one.value.is_finite()) {
            return Err(input(format!("{} has no logarithm", one.value)));
        }
        let cell = &mut sums[blocks[&one.block]][place(levels, &one.levels) * tasks.len() + tasks[one.task.as_str()]];
        cell.0 += one.value.ln();
        cell.1 += 1.0;
    }
    for cell in 0..cells {
        if sums.iter().all(|block| block[cell].1 == 0.0) {
            let which = split(levels, cell / tasks.len());
            let task = tasks.iter().find(|(_, at)| **at == cell % tasks.len()).map_or("", |(name, _)| name);
            return Err(input(format!("the combination {which:?} was never measured with `{task}`")));
        }
    }

    let mut found = Vec::new();
    for of in terms(levels, together) {
        let weights = contrast(levels, &of);
        let statistic = |chosen: &[usize]| {
            let mut effect = 0.0;
            for (combination, weight) in weights.iter().enumerate().filter(|(_, weight)| **weight != 0.0) {
                for task in 0..tasks.len() {
                    let cell = combination * tasks.len() + task;
                    let (sum, n) = chosen
                        .iter()
                        .fold((0.0, 0.0), |(sum, n), &block| (sum + sums[block][cell].0, n + sums[block][cell].1));
                    if n == 0.0 {
                        return None;
                    }
                    effect += weight * sum / n;
                }
            }
            Some(effect / tasks.len() as f64)
        };
        let log = bootstrap
            .bca(blocks.len(), statistic)
            .ok_or_else(|| input("too many combinations are missing in too many blocks for an interval"))?;
        found.push(Effect { of, ratio: log.map(f64::exp) });
    }
    Ok(found)
}

/// The place of a combination: the last factor changes the fastest.
fn place(levels: &[usize], combination: &[usize]) -> usize {
    levels.iter().zip(combination).fold(0, |place, (all, level)| place * all + level)
}

/// The combination in this place.
fn split(levels: &[usize], mut place: usize) -> Vec<usize> {
    let mut combination: Vec<_> = levels
        .iter()
        .rev()
        .map(|all| {
            let level = place % all;
            place /= all;
            level
        })
        .collect();
    combination.reverse();
    combination
}

/// Every group of up to `together` factors, with every level of them but the first one. The small groups come first.
fn terms(levels: &[usize], together: usize) -> Vec<Vec<(usize, usize)>> {
    let mut all: Vec<Vec<(usize, usize)>> = vec![Vec::new()];
    for (factor, count) in levels.iter().enumerate() {
        let shorter: Vec<_> = all.iter().filter(|term| term.len() < together).cloned().collect();
        for term in shorter {
            all.extend((1..*count).map(|level| term.iter().copied().chain([(factor, level)]).collect()));
        }
    }
    all.retain(|term| !term.is_empty());
    all.sort_by(|one, other| one.len().cmp(&other.len()).then_with(|| one.cmp(other)));
    all
}

/// How much each combination counts in an effect. The factors in it go from their first level to theirs, with the sign
/// that says so, and over all the levels of the others it is the mean.
fn contrast(levels: &[usize], of: &[(usize, usize)]) -> Vec<f64> {
    let all: usize = levels.iter().product();
    let others: usize = levels
        .iter()
        .enumerate()
        .filter(|(factor, _)| !of.iter().any(|one| one.0 == *factor))
        .map(|(_, n)| n)
        .product();
    (0..all)
        .map(|number| {
            let combination = split(levels, number);
            of.iter().fold(1.0 / others as f64, |weight, &(factor, level)| match combination[factor] {
                0 => -weight,
                other if other == level => weight,
                _ => 0.0,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    /// A design of 2 x 3 in which every effect is known, with a noise that belongs to the block.
    fn design(noise: f64, touch: f64) -> Vec<Observation> {
        let mut rng = Rng::new(2);
        let mut all = Vec::new();
        for block in 0..12 {
            let luck = (noise * (rng.unit() - 0.5)).exp();
            for one in 0..2 {
                for other in 0..3 {
                    for (task, size) in [("small", 1.0), ("large", 50.0)] {
                        let first = [1.0, 0.5][one];
                        let second = [1.0, 0.8, 1.25][other];
                        let both = if (one, other) == (1, 1) { touch } else { 1.0 };
                        let own = (0.02 * (rng.unit() - 0.5)).exp();
                        let value = 100.0 * size * first * second * both * luck * own;
                        all.push(Observation { levels: vec![one, other], task: task.into(), block, value });
                    }
                }
            }
        }
        all
    }

    fn few() -> Bootstrap {
        Bootstrap { resamples: 500, ..Default::default() }
    }

    fn near(effect: &Effect, truth: f64) {
        assert!((effect.ratio.estimate / truth - 1.0).abs() < 0.01, "{effect:?} is not {truth}");
        assert!(effect.ratio.low <= effect.ratio.estimate && effect.ratio.estimate <= effect.ratio.high);
    }

    #[test]
    fn what_each_factor_does_is_found_whatever_the_block_does() {
        let found = effects(&[2, 3], &design(2.0, 1.0), 2, &few()).unwrap();
        let of: Vec<_> = found.iter().map(|effect| effect.of.as_slice()).collect();
        let expected: [&[(usize, usize)]; 5] = [&[(0, 1)], &[(1, 1)], &[(1, 2)], &[(0, 1), (1, 1)], &[(0, 1), (1, 2)]];
        assert_eq!(of, expected);
        for (effect, truth) in found.iter().zip([0.5, 0.8, 1.25, 1.0, 1.0]) {
            near(effect, truth);
            assert!(effect.ratio.high / effect.ratio.low < 1.03, "the luck of a block is of all: {effect:?}");
        }
    }

    #[test]
    fn two_improvements_that_undo_each_other_are_an_interaction() {
        let found = effects(&[2, 3], &design(0.1, 1.5), 2, &few()).unwrap();
        near(&found[3], 1.5);
        near(&found[4], 1.0);
        // The main effect is the mean over the three levels of the other: 0.5 x the cube root of 1.5.
        near(&found[0], 0.5 * 1.5_f64.cbrt());
        assert_eq!(effects(&[2, 3], &design(0.1, 1.5), 1, &few()).unwrap().len(), 3);
    }

    #[test]
    fn a_combination_that_is_missing_is_named() {
        let mut missing = design(0.1, 1.0);
        missing.retain(|one| one.levels != [1, 2] || one.task != "large");
        let problem = effects(&[2, 3], &missing, 2, &few()).unwrap_err().to_string();
        assert!(problem.contains("[1, 2]") && problem.contains("large"), "{problem}");
        let mut odd = design(0.1, 1.0);
        odd[0].value = 0.0;
        assert!(effects(&[2, 3], &odd, 2, &few()).is_err());
        assert!(effects(&[2, 2], &design(0.1, 1.0), 2, &few()).is_err());
        assert!(effects(&[], &[], 2, &few()).is_err());
    }
}
