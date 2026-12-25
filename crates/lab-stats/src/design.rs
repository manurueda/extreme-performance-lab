//! What runs and in which order, the arms of a factorial design, and how many blocks are needed.

use crate::describe::Summary;
use crate::interval::{Interval, newcombe, normal_quantile, z_of};
use crate::rng::Rng;
use crate::{Error, input};
use lab_core::experiment::{Arm, Claude, Experiment, Role, Schedule};
use lab_core::run::Cache;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// More runs than this in one experiment are a mistake in its file.
const MOST_RUNS: usize = 1_000_000;

/// One run of a schedule. Arms and tasks are said by their place in the lists that whoever asked has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slot {
    /// Its place among all of them, from 0.
    pub order: u32,
    /// Its block, from 0. The runs to warm up are of block 0 and come before it.
    pub block: u32,
    /// Which arm.
    pub arm: usize,
    /// Which task. If there are no tasks it is 0.
    pub task: usize,
    /// Whether the caches have something.
    pub cache: Cache,
    /// How many run at once.
    pub copies: u32,
    /// It is only to warm up, and its result is thrown away.
    pub warmup: bool,
}

/// What runs, and in which order.
///
/// In each block every arm runs once with every task, for each number of copies and each state of the caches, in an
/// order that is drawn for that block. If the caches are cold and warm, first come all the runs of one state and then
/// those of the other, as the experiment has them. How many run at once goes up inside of that, and is not drawn, so
/// that whoever runs it can stop before the machine or the service has more than it can take. The same seed gives the
/// same order for ever, and with more blocks those that were there do not change: an experiment can go on where it
/// stopped.
///
/// To warm up, each arm runs `warmup` times before everything, with one task after another.
pub fn schedule(schedule: &Schedule, arms: usize, tasks: usize, copies: &[u32]) -> Result<Vec<Slot>, Error> {
    let tasks = tasks.max(1);
    let copies = if copies.is_empty() { &[1] } else { copies };
    let sizes = [arms, tasks, copies.len(), schedule.cache.len()];
    let in_block = sizes.iter().try_fold(1_usize, |all, size| all.checked_mul(*size));
    let all = in_block
        .and_then(|block| block.checked_mul(schedule.blocks as usize))
        .and_then(|all| all.checked_add(arms.checked_mul(schedule.warmup as usize)?))
        .filter(|all| *all <= MOST_RUNS)
        .ok_or_else(|| input(format!("that is more than {MOST_RUNS} runs")))?;

    let mut slots: Vec<Slot> = Vec::with_capacity(all);
    let mut add = |some: Vec<Slot>| {
        for slot in some {
            slots.push(Slot { order: slots.len() as u32, ..slot });
        }
    };
    let plain = Slot { order: 0, block: 0, arm: 0, task: 0, cache: Cache::Warm, copies: copies[0], warmup: false };
    // The parts of the seed from 0 are the blocks, and those from the other end are for warming up.
    for round in 0..schedule.warmup {
        let mut some: Vec<_> =
            (0..arms).map(|arm| Slot { arm, task: round as usize % tasks, warmup: true, ..plain }).collect();
        Rng::part(schedule.seed, u64::MAX - u64::from(round)).shuffle(&mut some);
        add(some);
    }
    let mut upwards = copies.to_vec();
    upwards.sort_unstable();
    for block in 0..schedule.blocks {
        let mut rng = Rng::part(schedule.seed, u64::from(block));
        for &cache in &schedule.cache {
            for &copies in &upwards {
                let mut some = Vec::with_capacity(arms * tasks);
                for task in 0..tasks {
                    some.extend((0..arms).map(|arm| Slot { block, arm, task, cache, copies, ..plain }));
                }
                rng.shuffle(&mut some);
                add(some);
            }
        }
    }
    Ok(slots)
}

/// One of the arms of an experiment, and which level of each factor it has.
#[derive(Debug, Clone, PartialEq)]
pub struct Combination {
    /// For each factor of the experiment, in its order, the place of the level. Empty if somebody wrote the arms.
    pub levels: Vec<usize>,
    /// The arm.
    pub arm: Arm,
}

/// The arms of an experiment: those that somebody wrote, or every combination of the levels of its factors.
///
/// The first level of every factor, all together, is the baseline. An arm has everything that its levels say. If two
/// factors say different things of the same, nobody could tell which of them did what, so that is an error; but the
/// texts for the instructions go one after another, and settings that are inside of different fields are put together.
pub fn arms(experiment: &Experiment) -> Result<Vec<Combination>, Error> {
    if experiment.factors.is_empty() {
        return Ok(experiment.arms.iter().map(|arm| Combination { levels: Vec::new(), arm: arm.clone() }).collect());
    }
    let factors = &experiment.factors;
    let all = factors.iter().try_fold(1_usize, |all, factor| all.checked_mul(factor.levels.len()));
    let all = all.filter(|all| *all <= 4096).ok_or_else(|| input("the factors make more than 4096 arms"))?;
    let mut made = Vec::with_capacity(all);
    for number in 0..all {
        // The last factor changes the fastest, as when somebody writes a table.
        let mut rest = number;
        let mut levels = vec![0; factors.len()];
        for (place, factor) in factors.iter().enumerate().rev() {
            levels[place] = rest % factor.levels.len();
            rest /= factor.levels.len();
        }
        let chosen: Vec<&Arm> = factors.iter().zip(&levels).map(|(factor, &level)| &factor.levels[level]).collect();
        let mut arm = Arm {
            name: chosen.iter().map(|level| level.name.as_str()).collect::<Vec<_>>().join(" + "),
            role: if number == 0 { Role::Baseline } else { Role::Candidate },
            ..Arm::default()
        };
        for level in chosen {
            merge(&mut arm, level).map_err(|what| input(format!("in `{}` two factors say {what}", arm.name)))?;
        }
        made.push(Combination { levels, arm });
    }
    let mut names = std::collections::BTreeSet::new();
    match made.iter().find(|one| !names.insert(&one.arm.name)) {
        Some(twice) => Err(input(format!("two combinations are called `{}`", twice.arm.name))),
        None => Ok(made),
    }
}

/// Puts what a level says into an arm. What cannot be put together is the error.
fn merge(arm: &mut Arm, level: &Arm) -> Result<(), String> {
    fn maps<T: Clone + PartialEq>(
        what: &str,
        into: &mut BTreeMap<String, T>,
        from: &BTreeMap<String, T>,
    ) -> Result<(), String> {
        for (name, value) in from {
            if into.insert(name.clone(), value.clone()).is_some_and(|old| old != *value) {
                return Err(format!("what {what} `{name}` is"));
            }
        }
        Ok(())
    }
    fn one<T: Clone + PartialEq>(what: &str, into: &mut Option<T>, from: &Option<T>) -> Result<(), String> {
        match (&into, from) {
            (Some(old), Some(new)) if old != new => Err(format!("what `{what}` is")),
            (None, Some(new)) => {
                *into = Some(new.clone());
                Ok(())
            }
            _ => Ok(()),
        }
    }
    maps("the variable", &mut arm.vars, &level.vars)?;
    maps("the environment variable", &mut arm.env, &level.env)?;
    match (arm.cuts.is_empty(), level.cuts.is_empty()) {
        (true, _) => arm.cuts.clone_from(&level.cuts),
        (false, false) if arm.cuts != level.cuts => return Err("when it is cut".to_owned()),
        _ => {}
    }
    arm.if_asked |= level.if_asked;
    for one in &level.offers {
        if !arm.offers.contains(one) {
            arm.offers.push(one.clone());
        }
    }
    // Every field by its name: whoever adds one to `Claude` has to say here how two of them go together.
    let Claude {
        program,
        model,
        effort,
        mode,
        permission_mode,
        setting_sources,
        settings,
        append_system_prompt,
        mcp_config,
        tools,
        files,
        arguments,
        simulate,
        session,
        sdk,
        conversation,
        process,
        plugins,
        terminal,
    } = &level.claude;
    let claude = &mut arm.claude;
    one("program", &mut claude.program, program)?;
    one("model", &mut claude.model, model)?;
    one("effort", &mut claude.effort, effort)?;
    one("mode", &mut claude.mode, mode)?;
    one("permission_mode", &mut claude.permission_mode, permission_mode)?;
    one("setting_sources", &mut claude.setting_sources, setting_sources)?;
    one("mcp_config", &mut claude.mcp_config, mcp_config)?;
    one("tools", &mut claude.tools, tools)?;
    one("simulate", &mut claude.simulate, simulate)?;
    one("session", &mut claude.session, session)?;
    one("sdk", &mut claude.sdk, sdk)?;
    one("conversation", &mut claude.conversation, conversation)?;
    one("process", &mut claude.process, process)?;
    one("plugins", &mut claude.plugins, plugins)?;
    one("terminal", &mut claude.terminal, terminal)?;
    maps("the file", &mut claude.files, files)?;
    claude.arguments.extend(arguments.iter().cloned());
    if let Some(text) = append_system_prompt {
        let before = claude.append_system_prompt.take();
        claude.append_system_prompt = Some(before.map_or_else(|| text.clone(), |before| format!("{before}\n\n{text}")));
    }
    match (&mut claude.settings, settings) {
        (Some(into), Some(from)) => json(into, from, "settings")?,
        (into @ None, Some(from)) => *into = Some(from.clone()),
        (_, None) => {}
    }
    Ok(())
}

/// Puts two values of JSON together, field by field.
fn json(into: &mut serde_json::Value, from: &serde_json::Value, name: &str) -> Result<(), String> {
    use serde_json::Value::Object;
    match (into, from) {
        (Object(into), Object(from)) => {
            for (field, value) in from {
                match into.get_mut(field) {
                    Some(old) => json(old, value, &format!("{name}.{field}"))?,
                    None => {
                        into.insert(field.clone(), value.clone());
                    }
                }
            }
            Ok(())
        }
        (into, from) if into == from => Ok(()),
        _ => Err(format!("what `{name}` is")),
    }
}

/// How much one block differs from the next, seen in a few runs before the experiment. It is what says how many blocks
/// are needed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pilot {
    /// How many blocks it had.
    pub blocks: usize,
    /// The standard deviation, between blocks, of the logarithm of how many times faster the candidate was.
    pub spread: f64,
}

impl Pilot {
    /// From how many times faster the candidate was in each block. Nothing with fewer than two blocks.
    pub fn from_ratios(ratios: &[f64]) -> Option<Self> {
        if ratios.iter().any(|ratio| *ratio <= 0.0) {
            return None;
        }
        let logs: Vec<_> = ratios.iter().map(|ratio| ratio.ln()).collect();
        Some(Self { blocks: logs.len(), spread: Summary::of(&logs)?.sd? })
    }

    /// From the interval of a speedup over so many blocks, such as [`crate::Comparison::speedup`]. It is the better
    /// one if there is an interval, because it knows that a median needs more samples than a mean.
    pub fn from_interval(speedup: &Interval, blocks: usize) -> Option<Self> {
        if blocks < 2 || speedup.low <= 0.0 {
            return None;
        }
        let half = (speedup.high.ln() - speedup.low.ln()) / 2.0;
        // Drawing again from n blocks sees (n - 1) / n of the variance.
        let spread = half / z_of(speedup.confidence) * (blocks as f64 / (blocks as f64 - 1.0)).sqrt();
        Some(Self { blocks, spread: spread * (blocks as f64).sqrt() })
    }

    /// The same with a larger spread, that only one in five pilots like this one would have missed. A few blocks see a
    /// spread that is often too small, and whoever plans with it falls short.
    pub fn cautious(self) -> Self {
        let free = self.blocks.saturating_sub(1).max(1) as f64;
        // The quantile of chi squared, by Wilson and Hilferty.
        let part = 2.0 / (9.0 * free);
        let chi = free * (1.0 - part + normal_quantile(0.2) * part.sqrt()).max(0.05).powi(3);
        Self { spread: self.spread * (free / chi).sqrt(), ..self }
    }

    /// How many blocks it takes until the interval of the speedup goes this far to each side, as a part of it: 0.05 is
    /// from 5% less to 5% more.
    pub fn blocks_for_precision(&self, precision: f64, confidence: f64) -> Result<u64, Error> {
        if !(precision > 0.0 && precision.is_finite()) {
            return Err(input("a precision is more than nothing"));
        }
        self.blocks_for(precision.ln_1p(), 0.0, confidence)
    }

    /// How many blocks it takes to be sure, with this probability (`power`, such as 0.8), that a candidate which is
    /// really `speedup` times faster is more than `at_least` times faster.
    pub fn blocks_for_power(&self, speedup: f64, at_least: f64, confidence: f64, power: f64) -> Result<u64, Error> {
        if !(at_least > 0.0 && speedup > at_least && speedup.is_finite()) {
            return Err(input("nothing shows that it is faster than it really is"));
        }
        if !(0.5..1.0).contains(&power) {
            return Err(input("the power goes from 0.5 to 1"));
        }
        self.blocks_for((speedup / at_least).ln(), normal_quantile(power), confidence)
    }

    fn blocks_for(&self, distance: f64, power: f64, confidence: f64) -> Result<u64, Error> {
        if !(confidence > 0.0 && confidence < 1.0) {
            return Err(input("the confidence goes from 0 to 1"));
        }
        let z = z_of(confidence);
        // The last part is for the spread, which will not be known either (Guenther, 1981).
        let blocks = ((z + power) * self.spread / distance).powi(2) + z * z / 2.0;
        if blocks.is_nan() || blocks > 1e12 {
            return Err(input("no number of blocks is enough for that"));
        }
        Ok((blocks.ceil() as u64).max(crate::decide::FEWEST_BLOCKS as u64))
    }
}

/// How many runs of each arm it takes to show that a candidate is not worse than `margin`, if both are accepted at this
/// rate. Nothing if a million are not enough. It is a surprise the first time: with a margin of 5% and arms that never
/// fail, it takes 73.
pub fn runs_to_show_quality(rate: f64, margin: f64, confidence: f64) -> Option<u64> {
    if !(0.0..=1.0).contains(&rate) || margin <= 0.0 {
        return None;
    }
    let enough = |runs: u64| {
        let good = ((runs as f64 * rate).round() as u64).min(runs);
        newcombe((good, runs), (good, runs), confidence).is_some_and(|difference| difference.low > -margin)
    };
    let mut high = 1;
    while !enough(high) {
        high *= 2;
        if high > 1 << 20 {
            return None;
        }
    }
    let mut low = high / 2;
    while high - low > 1 {
        let middle = low + (high - low) / 2;
        if enough(middle) { high = middle } else { low = middle }
    }
    Some(high)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;
    use proptest::prelude::*;
    use std::collections::BTreeSet;

    fn plan(blocks: u32, seed: u64) -> Schedule {
        Schedule { blocks, seed, cache: vec![Cache::Cold, Cache::Warm], ..Schedule::default() }
    }

    proptest! {
        #[test]
        fn every_arm_runs_once_with_every_task_in_every_block(
            blocks in 1..6_u32, arms in 1..5_usize, tasks in 0..4_usize, seed: u64,
        ) {
            let slots = schedule(&plan(blocks, seed), arms, tasks, &[1, 4]).unwrap();
            let different: BTreeSet<_> =
                slots.iter().map(|slot| (slot.block, slot.arm, slot.task, slot.cache, slot.copies)).collect();
            prop_assert_eq!(slots.len(), blocks as usize * arms * tasks.max(1) * 4);
            prop_assert_eq!(different.len(), slots.len());
            prop_assert!(slots.iter().enumerate().all(|(place, slot)| slot.order as usize == place));
            prop_assert!(slots.windows(2).all(|two| two[0].block <= two[1].block));
            // More blocks do not change those that were there.
            let more = schedule(&plan(blocks + 3, seed), arms, tasks, &[1, 4]).unwrap();
            prop_assert_eq!(&more[..slots.len()], &slots[..]);
        }
    }

    #[test]
    fn how_many_run_at_once_goes_up_in_each_block() {
        let slots = schedule(&plan(2, 1), 3, 2, &[4, 1, 16]).unwrap();
        for part in slots.chunks(3 * 2 * 3) {
            assert!(part.iter().all(|slot| (slot.block, slot.cache) == (part[0].block, part[0].cache)));
            assert!(part.windows(2).all(|two| two[0].copies <= two[1].copies), "{part:?}");
        }
    }

    #[test]
    fn each_block_has_an_order_of_its_own() {
        let order = |seed: u64, block: u32| -> Vec<usize> {
            let slots = schedule(&Schedule { cache: vec![Cache::Warm], ..plan(8, seed) }, 6, 1, &[]).unwrap();
            slots.iter().filter(|slot| slot.block == block).map(|slot| slot.arm).collect()
        };
        assert_ne!(order(1, 0), order(1, 1));
        assert_ne!(order(1, 0), order(2, 0));
        // Nobody is always the first one.
        let first: BTreeSet<_> = (0..8).map(|block| order(1, block)[0]).collect();
        assert!(first.len() > 2, "{first:?}");
    }

    #[test]
    fn warming_up_comes_before_and_changes_nothing_after() {
        let warm = Schedule { warmup: 3, ..plan(2, 5) };
        let slots = schedule(&warm, 2, 2, &[1]).unwrap();
        let (before, after) = slots.split_at(6);
        assert!(before.iter().all(|slot| slot.warmup) && after.iter().all(|slot| !slot.warmup));
        assert_eq!(before.iter().filter(|slot| slot.arm == 0).map(|slot| slot.task).collect::<Vec<_>>(), [0, 1, 0]);
        let without = schedule(&plan(2, 5), 2, 2, &[1]).unwrap();
        assert!(after.iter().zip(&without).all(|(one, other)| Slot { order: other.order, ..*one } == *other));
        assert!(schedule(&plan(u32::MAX, 1), usize::MAX, 2, &[1]).is_err());
    }

    fn factorial(factors: &str) -> Experiment {
        toml::from_str(&format!(
            r#"
            id = "EXP-0001"
            title = "t"
            line = "terminal"
            hypothesis = "h"
            impact = "low"
            owner = "o"
            rollback = "r"
            metrics = {{ primary = "wall_ms" }}
            workload = {{ kind = "command", command = ["{{shell}}"] }}
            {factors}
            "#
        ))
        .unwrap()
    }

    #[test]
    fn factors_make_every_combination() {
        let experiment = factorial(
            r#"
            [[factor]]
            name = "shell"
            [[factor.levels]]
            name = "zsh"
            vars = { shell = "zsh" }
            claude = { settings = { env = { A = "1" } }, append_system_prompt = "One." }
            [[factor.levels]]
            name = "bash"
            vars = { shell = "bash" }
            [[factor]]
            name = "mux"
            [[factor.levels]]
            name = "none"
            [[factor.levels]]
            name = "tmux"
            env = { TMUX = "1" }
            claude = { settings = { env = { B = "2" } }, append_system_prompt = "Two.", arguments = ["-x"] }
            [[factor.levels]]
            name = "screen"
            "#,
        );
        assert_eq!(experiment.problems(), Vec::<String>::new());
        let made = arms(&experiment).unwrap();
        let names: Vec<_> = made.iter().map(|one| one.arm.name.as_str()).collect();
        assert_eq!(names, ["zsh + none", "zsh + tmux", "zsh + screen", "bash + none", "bash + tmux", "bash + screen"]);
        assert_eq!(made[4].levels, [1, 1]);
        assert_eq!(made.iter().filter(|one| one.arm.role == Role::Baseline).count(), 1);
        assert_eq!(made[0].arm.role, Role::Baseline);
        let both = &made[1].arm;
        assert_eq!((both.vars["shell"].as_str(), both.env["TMUX"].as_str()), ("zsh", "1"));
        assert_eq!(both.claude.settings, Some(serde_json::json!({ "env": { "A": "1", "B": "2" } })));
        assert_eq!(both.claude.append_system_prompt.as_deref(), Some("One.\n\nTwo."));
        assert_eq!(both.claude.arguments, ["-x"]);
    }

    #[test]
    fn two_factors_cannot_change_the_same() {
        for (one, other, what) in [
            (r#"vars = { shell = "zsh" }"#, r#"vars = { shell = "bash" }"#, "variable `shell`"),
            (r#"claude = { effort = "low" }"#, r#"claude = { effort = "high" }"#, "`effort`"),
            (
                "claude = { settings = { env = { A = 1 } } }",
                "claude = { settings = { env = { A = 2 } } }",
                "`settings.env.A`",
            ),
        ] {
            let text = format!(
                r#"
                [[factor]]
                name = "one"
                levels = [{{ name = "a" }}, {{ name = "b", {one} }}]
                [[factor]]
                name = "other"
                levels = [{{ name = "c" }}, {{ name = "d", {other} }}]
                "#
            );
            let problem = arms(&factorial(&text)).unwrap_err().to_string();
            assert!(problem.contains(what) && problem.contains("b + d"), "{problem}");
        }
    }

    #[test]
    fn the_blocks_are_those_of_the_books() {
        // A paired test of an effect of half a standard deviation, at 95% with 80% of power, takes 34 pairs.
        let pilot = Pilot { blocks: 10, spread: 0.2 };
        assert_eq!(pilot.blocks_for_power(0.1_f64.exp(), 1.0, 0.95, 0.8), Ok(34));
        // And an interval of a tenth of a deviation to each side, 385 and what the unknown spread adds.
        assert_eq!(pilot.blocks_for_precision(0.02_f64.exp_m1(), 0.95), Ok(387));
        assert_eq!(pilot.blocks_for_precision(10.0, 0.95), Ok(5));
        assert!(pilot.blocks_for_power(1.05, 1.05, 0.95, 0.8).is_err());
        assert!(pilot.blocks_for_precision(0.0, 0.95).is_err());
        assert!(Pilot { blocks: 5, spread: f64::NAN }.blocks_for_precision(0.1, 0.95).is_err());
    }

    #[test]
    fn a_small_pilot_is_not_to_be_trusted() {
        let pilot = Pilot::from_ratios(&[1.0, 1.1, 0.9, 1.05, 0.95]).unwrap();
        // The quantile 0.2 of chi squared with 4 degrees of freedom is 1.649.
        assert!((pilot.cautious().spread / pilot.spread - (4.0_f64 / 1.649).sqrt()).abs() < 0.01);
        assert_eq!(Pilot::from_ratios(&[1.0]), None);
        assert_eq!(Pilot::from_ratios(&[1.0, 0.0]), None);
    }

    #[test]
    fn an_interval_tells_the_spread_that_it_came_from() {
        let mut rng = Rng::new(8);
        let logs: Vec<f64> = (0..200).map(|_| 0.1 * normal_quantile(rng.unit().max(1e-9))).collect();
        let bootstrap = crate::Bootstrap { resamples: 2000, ..Default::default() };
        let interval = bootstrap.percentile(logs.len(), |chosen| {
            Some((chosen.iter().map(|&one| logs[one]).sum::<f64>() / chosen.len() as f64).exp())
        });
        let pilot = Pilot::from_interval(&interval.unwrap(), logs.len()).unwrap();
        assert!((pilot.spread - 0.1).abs() < 0.015, "{pilot:?}");
    }

    #[test]
    fn quality_takes_more_runs_than_speed() {
        assert_eq!(runs_to_show_quality(1.0, 0.05, 0.95), Some(73));
        assert!(runs_to_show_quality(0.8, 0.05, 0.95).unwrap() > 400);
        assert_eq!(runs_to_show_quality(1.0, 0.0, 0.95), None);
        assert_eq!(runs_to_show_quality(0.5, 1e-6, 0.95), None);
    }
}
