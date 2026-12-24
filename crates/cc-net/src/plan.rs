//! Taking turns.
//!
//! A network changes from one minute to the next, so measuring one thing and then the other compares two moments. Here
//! everybody is tried once in each round, and each round draws its own order.

use crate::arm::Arm;
use crate::units::Dice;
use lab_core::measure::{Measure, Unit};
use std::time::Duration;
use tokio::time::{Instant, sleep_until};

/// How many times, and how often.
#[derive(Debug, Clone, Copy)]
pub struct Plan {
    /// How many tries for each.
    pub rounds: u32,
    /// The time between a round and the next. If a round takes longer, the next one starts right after it.
    pub every: Duration,
    /// What the orders are drawn from.
    pub seed: u64,
}

/// How it went.
#[derive(Debug, Default)]
pub struct Outcome {
    /// The main number of each arm, round by round. Nothing where a try failed.
    pub rounds: Vec<Vec<Option<f64>>>,
    /// Whether somebody stopped it before the end.
    pub stopped: bool,
}

/// Tries every arm once in each round, in a drawn order and spread over the time of the round.
pub async fn run(arms: &mut [Arm], plan: Plan, stop: &mut (impl Future<Output = ()> + Unpin)) -> Outcome {
    let mut rounds = Vec::new();
    let work = async {
        let mut dice = Dice::new(plan.seed);
        let mut order: Vec<usize> = (0..arms.len()).collect();
        let step = plan.every / u32::try_from(arms.len().max(1)).unwrap_or(u32::MAX);
        let mut due = Instant::now();
        for _ in 0..plan.rounds {
            dice.shuffle(&mut order);
            let mut found = vec![None; arms.len()];
            for at in &order {
                sleep_until(due).await;
                found[*at] = arms[*at].once().await;
                due = (due + step).max(Instant::now());
            }
            rounds.push(found);
        }
    };
    let stopped = tokio::select! {
        () = work => false,
        () = stop => true,
    };
    for arm in arms.iter_mut() {
        arm.finish();
        if stopped {
            arm.measure.notes.push("somebody stopped it before the end".to_owned());
        }
    }
    Outcome { rounds, stopped }
}

/// How much more each arm took than the first one, round by round, where both have a number.
pub fn differences(arms: &[Arm], outcome: &Outcome) -> Vec<Measure> {
    let Some((first, others)) = arms.split_first() else { return Vec::new() };
    let one = |(at, arm): (usize, &Arm)| {
        let mut measure = Measure::new("net.compare").label("metric", arm.step.main_metric());
        for (side, labels) in [("this", &arm.measure.labels), ("first", &first.measure.labels)] {
            for (name, value) in labels {
                // What is the same in both does not tell them apart.
                if arm.measure.labels.get(name) != first.measure.labels.get(name) {
                    measure.labels.insert(format!("{side}.{name}"), value.clone());
                }
            }
        }
        for round in &outcome.rounds {
            match (round[0], round[at + 1]) {
                (Some(first), Some(this)) => measure.sample("difference_ms", Unit::Ms, this - first),
                _ => measure.failed("one of the two has no number in this round"),
            }
        }
        measure
    };
    others.iter().enumerate().map(one).collect()
}
