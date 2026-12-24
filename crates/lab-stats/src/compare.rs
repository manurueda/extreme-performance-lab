//! One arm against another, task by task.
//!
//! Each task is compared with itself, and what is said about all of them is the geometric mean of those ratios: so a
//! long task does not hide a short one, and twice as fast in one makes up for half as fast in another. The intervals
//! draw whole blocks, with everything that ran in them, because the runs of one block were close in time and shared
//! the same luck. They speak about these tasks, and not about others that nobody ran.

use crate::describe::{Summary, median, median_interval};
use crate::interval::{Bootstrap, Interval, wilson};
use crate::{Error, input};
use lab_core::run::{Cache, Dataset, Outcome, RunRecord};
use lab_core::{Observed, TaskId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// What has to be the same for two runs to be of the same thing.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TaskKey {
    /// The task, if there was one.
    pub task: Option<TaskId>,
    /// Whether the caches had something.
    pub cache: Cache,
    /// How many ran at once.
    pub copies: u32,
}

impl TaskKey {
    /// The one of this run.
    pub fn of(run: &RunRecord) -> Self {
        Self { task: run.task.clone(), cache: run.cache, copies: run.copies }
    }
}

impl std::fmt::Display for TaskKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.task.as_ref().map_or("the command", TaskId::as_str))?;
        if self.cache == Cache::Cold {
            f.write_str(", cold")?;
        }
        if self.copies != 1 {
            write!(f, ", {} at once", self.copies)?;
        }
        Ok(())
    }
}

/// What the runs of one arm say by themselves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Side {
    /// How many runs count.
    pub runs: usize,
    /// How many of them were accepted.
    pub accepted: usize,
    /// How many could not be compared: another model, fast mode, another version.
    pub invalid: usize,
    /// How many we stopped ourselves.
    pub stopped: usize,
    /// How many were accepted, and nobody knows the metric of.
    pub unmeasured: usize,
    /// The accepted ones, of those that count.
    pub success: Option<Interval>,
    /// The metric in accepted runs.
    pub summary: Option<Summary>,
    /// The median of the metric in accepted runs, with its interval.
    pub median: Option<Interval>,
    /// What was spent in all the runs that count, divided by those that were accepted.
    pub cost_per_accepted_usd: Observed<f64>,
}

impl Side {
    /// What these runs of one arm say about a metric.
    pub fn of<'a>(runs: impl IntoIterator<Item = &'a RunRecord>, metric: &str, bootstrap: &Bootstrap) -> Self {
        let runs: Vec<_> = runs.into_iter().collect();
        let valid: Vec<_> = runs.iter().copied().filter(|run| run.valid()).collect();
        let stopped = runs.iter().filter(|run| !run.outcome.counts()).count();
        let accepted = valid.iter().filter(|run| run.outcome.accepted()).count();
        let (values, blocks): (Vec<_>, Vec<_>) =
            valid.iter().filter_map(|run| Some((accepted_value(run, metric)?, run.block))).unzip();
        Self {
            runs: valid.len(),
            accepted,
            invalid: runs.len() - valid.len() - stopped,
            stopped,
            unmeasured: accepted - values.len(),
            success: wilson(accepted as u64, valid.len() as u64, bootstrap.confidence),
            summary: Summary::of(&values),
            median: median_interval(&values, Some(&blocks), bootstrap),
            cost_per_accepted_usd: cost_per_accepted(&valid),
        }
    }
}

/// The metric of a run, by its name in `docs/metrics.md`.
pub fn value(run: &RunRecord, metric: &str) -> Observed<f64> {
    let of = |field: Option<f64>| Observed::from_option(field, "the record does not say it");
    let tokens = |count: fn(&lab_core::event::Usage) -> u64| run.usage.clone().map(|usage| count(&usage) as f64);
    match metric {
        "tvc_ms" => of(run.tvc_ms),
        "first_delivery_ms" => of(run.first_delivery_ms),
        "validation_ms" => of(run.validation_ms),
        "cost_usd" => run.cost_usd.clone(),
        "input_tokens" => tokens(|usage| usage.input),
        "output_tokens" => tokens(|usage| usage.output),
        "cache_read_tokens" => tokens(|usage| usage.cache_read),
        "cache_write_tokens" => tokens(|usage| usage.cache_write),
        other => run.metrics.get(other).cloned().unwrap_or_else(|| Observed::unknown("the record does not say it")),
    }
}

/// The metric of a run that was accepted, if it is a number.
fn accepted_value(run: &RunRecord, metric: &str) -> Option<f64> {
    let known = value(run, metric).value().copied().filter(|one| one.is_finite());
    known.filter(|_| run.valid() && run.outcome.accepted())
}

/// What was spent in these runs, divided by those that were accepted. Unknown if one of them does not say what it cost:
/// what is not known is not free.
pub fn cost_per_accepted(runs: &[&RunRecord]) -> Observed<f64> {
    let silent = runs.iter().filter(|run| run.cost_usd.value().is_none()).count();
    if silent > 0 {
        return Observed::unknown(format!("{silent} of {} runs do not say what they cost", runs.len()));
    }
    let accepted = runs.iter().filter(|run| run.outcome.accepted()).count();
    if accepted == 0 {
        return Observed::unknown("no run was accepted");
    }
    let spent: f64 = runs.iter().filter_map(|run| run.cost_usd.value()).sum();
    if runs.iter().all(|run| run.cost_usd.is_known()) {
        Observed::Known(spent / accepted as f64)
    } else {
        Observed::estimated(spent / accepted as f64, "some of the costs are estimates")
    }
}

/// Whether more of a metric is better, by the unit in its name. For a count or a part of a whole nobody can tell.
pub fn more_is_better(metric: &str) -> Option<bool> {
    let words: Vec<_> = metric.split('_').collect();
    let has = |word: &str| words.contains(&word);
    if has("tps") || metric.contains("_per_s") || metric.contains("_per_h") || metric == "success_rate" {
        Some(true)
    } else if ["ms", "usd", "bytes", "mj", "tokens"].into_iter().any(has) {
        Some(false)
    } else {
        None
    }
}

/// How a try to get something right went on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ended {
    /// It was right at this time.
    Succeeded(f64),
    /// It ended and was wrong, so it will never be right.
    Never,
    /// Nobody looked after this time. Until then it was not right.
    Censored(f64),
}

impl Ended {
    /// How a run went on.
    pub fn of(run: &RunRecord) -> Self {
        match (run.restricted(), &run.outcome) {
            ((time, true), _) => Self::Succeeded(time),
            // It did not end: if somebody had waited longer, who knows.
            ((time, false), Outcome::TimedOut | Outcome::Accepted | Outcome::Stopped { .. }) => Self::Censored(time),
            ((_, false), Outcome::Rejected { .. } | Outcome::Failed { .. }) => Self::Never,
        }
    }
}

/// The restricted mean time to success: how long it takes on average until it is right, if nobody waits longer than
/// the horizon. What is never right takes the whole horizon.
///
/// It is the area under the curve of Kaplan and Meier, so whatever was only watched until some moment counts until then
/// and does not pull the mean to either side. When everything was watched until the horizon, it is the plain mean.
/// Nothing if there are no tries, or if nobody was watching any more before the horizon.
pub fn restricted_mean(tries: &[Ended], horizon: f64) -> Option<f64> {
    if tries.is_empty() || !(horizon.is_finite() && horizon > 0.0) {
        return None;
    }
    // At the same instant, first who succeeds and then who leaves.
    let mut leaving: Vec<(f64, bool)> = Vec::with_capacity(tries.len());
    for one in tries {
        match *one {
            Ended::Succeeded(time) | Ended::Censored(time) if time.is_nan() || time < 0.0 => return None,
            Ended::Succeeded(time) if time <= horizon => leaving.push((time, true)),
            Ended::Censored(time) if time < horizon => leaving.push((time, false)),
            _ => {}
        }
    }
    leaving.sort_by(|one, other| one.0.total_cmp(&other.0).then(other.1.cmp(&one.1)));
    let (mut watched, mut waiting, mut area, mut since) = (tries.len() as f64, 1.0, 0.0, 0.0);
    // How many were waiting, of how many, when somebody last left without succeeding. Dividing once and not at each
    // step keeps the result exact when nobody does.
    let mut last_left = (waiting, watched);
    for (time, succeeded) in leaving {
        area += waiting * (time - since);
        since = time;
        watched -= 1.0;
        if succeeded {
            waiting = last_left.0 * (watched / last_left.1);
        } else if watched == 0.0 {
            return None;
        } else {
            last_left = (waiting, watched);
        }
    }
    Some(area + waiting * (horizon - since))
}

/// The restricted mean time to success of two arms, with the same horizon for both.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Restricted {
    /// The horizon: the shortest time that any of these runs had. For several tasks, the mean of theirs.
    pub horizon_ms: f64,
    /// The one of the baseline. For several tasks, the mean of theirs.
    pub baseline_ms: f64,
    /// The one of the candidate.
    pub candidate_ms: f64,
    /// How many times faster the candidate is, failures and all.
    pub speedup: Option<Interval>,
    /// How much less it takes. If it takes more, it is negative.
    pub saved_ms: Option<Interval>,
}

/// Two arms in one task.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskComparison {
    /// Which task, and how it ran.
    pub key: TaskKey,
    /// What the baseline did.
    pub baseline: Side,
    /// What the candidate did.
    pub candidate: Side,
    /// How many times better the candidate is, by the medians of accepted runs. Over 1 it is better, whatever the
    /// metric.
    pub speedup: Option<Interval>,
    /// With the failures inside. Only for the time to verified completion.
    pub restricted: Option<Restricted>,
}

/// Two arms in all the tasks that both did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Comparison {
    /// What was compared.
    pub metric: String,
    /// Whether more of it is better.
    pub more_is_better: bool,
    /// Where the numbers come from. Nothing if there is no run.
    pub dataset: Option<Dataset>,
    /// How many blocks have a run that counts.
    pub blocks: usize,
    /// What the baseline did, in the tasks that both did.
    pub baseline: Side,
    /// What the candidate did, in the tasks that both did.
    pub candidate: Side,
    /// Task by task.
    pub tasks: Vec<TaskComparison>,
    /// The geometric mean of the ratios of the tasks where both have accepted runs. Over 1 the candidate is better.
    pub speedup: Option<Interval>,
    /// The same, with the failures inside.
    pub restricted: Option<Restricted>,
    /// What an accepted task costs with the candidate, for each dollar that it costs with the baseline.
    pub cost_ratio: Option<Interval>,
    /// The tasks where only one arm has runs that count. They are in no number.
    pub alone: Vec<TaskKey>,
}

impl Comparison {
    /// The improvement as a part of the baseline, from how many times better it is: a time that is half improves by
    /// 0.5, and a speed that is double improves by 1.
    pub fn improvement(&self, speedup: Interval) -> Interval {
        speedup.map(|times| if self.more_is_better { times - 1.0 } else { 1.0 - 1.0 / times })
    }
}

/// The runs of one task that count, by the block in which they were.
struct Cell<'a> {
    key: TaskKey,
    horizon: f64,
    baseline: Vec<Vec<&'a RunRecord>>,
    candidate: Vec<Vec<&'a RunRecord>>,
}

impl<'a> Cell<'a> {
    /// Both arms, with a statistic of each one for the blocks that were drawn.
    fn both(&self, chosen: &[usize], of: impl Fn(&[&'a RunRecord]) -> Option<f64>) -> Option<(f64, f64)> {
        let runs = |side: &[Vec<&'a RunRecord>]| -> Vec<_> { chosen.iter().flat_map(|&b| &side[b]).copied().collect() };
        Some((of(&runs(&self.baseline))?, of(&runs(&self.candidate))?))
    }

    fn medians(&self, chosen: &[usize], metric: &str) -> Option<(f64, f64)> {
        self.both(chosen, |runs| median(&runs.iter().filter_map(|run| accepted_value(run, metric)).collect::<Vec<_>>()))
    }

    fn restricted(&self, chosen: &[usize]) -> Option<(f64, f64)> {
        self.both(chosen, |runs| {
            restricted_mean(&runs.iter().map(|run| Ended::of(run)).collect::<Vec<_>>(), self.horizon)
        })
    }

    fn costs(&self, chosen: &[usize]) -> Option<(f64, f64)> {
        self.both(chosen, |runs| cost_per_accepted(runs).value().copied())
    }
}

/// How many times one number has the other. Two nothings are the same.
fn ratio(over: f64, under: f64) -> Option<f64> {
    if over == 0.0 && under == 0.0 {
        return Some(1.0);
    }
    (over > 0.0 && under > 0.0).then(|| over / under)
}

/// The geometric mean of a ratio over some tasks. Nothing if one of them has none.
fn geometric<'a, 'r: 'a>(
    cells: impl IntoIterator<Item = &'a Cell<'r>>,
    of: impl Fn(&Cell<'r>) -> Option<f64>,
) -> Option<f64> {
    let logs: Option<Vec<f64>> = cells.into_iter().map(|cell| of(cell).map(f64::ln)).collect();
    logs.filter(|logs| !logs.is_empty()).map(|logs| crate::describe::mean(&logs).exp())
}

/// Compares two arms in a metric. Runs that are not valid are counted and left out.
///
/// Whoever calls says which runs can be compared: what is not the same in their environments has to be already among
/// the `problems` of each run.
pub fn compare<'a>(
    baseline: impl IntoIterator<Item = &'a RunRecord>,
    candidate: impl IntoIterator<Item = &'a RunRecord>,
    metric: &str,
    more: Option<bool>,
    bootstrap: &Bootstrap,
) -> Result<Comparison, Error> {
    let more = more.or_else(|| more_is_better(metric)).ok_or_else(|| Error::Direction(metric.to_owned()))?;
    let sides = [baseline.into_iter().collect::<Vec<_>>(), candidate.into_iter().collect::<Vec<_>>()];
    let all = || sides.iter().flatten().copied();
    let dataset = all().next().map(|run| run.dataset);
    if let Some((one, other)) = dataset.zip(all().map(|run| run.dataset).find(|other| Some(*other) != dataset)) {
        return Err(Error::MixedDatasets(one, other));
    }
    let mut seen = BTreeSet::new();
    if let Some(twice) = all().find(|run| !seen.insert(&run.run_id)) {
        return Err(input(format!("the run {} is there twice", twice.run_id)));
    }

    let blocks: Vec<u32> =
        all().filter(|run| run.valid()).map(|run| run.block).collect::<BTreeSet<_>>().into_iter().collect();
    let mut found = BTreeMap::<TaskKey, [Vec<Vec<&RunRecord>>; 2]>::new();
    for (side, runs) in sides.iter().enumerate() {
        for run in runs.iter().filter(|run| run.valid()) {
            let cell = found
                .entry(TaskKey::of(run))
                .or_insert_with(|| [vec![Vec::new(); blocks.len()], vec![Vec::new(); blocks.len()]]);
            let place = blocks.partition_point(|block| *block < run.block);
            cell[side][place].push(run);
        }
    }
    let mut alone = Vec::new();
    let mut cells = Vec::new();
    for (key, [baseline, candidate]) in found {
        if baseline.iter().all(Vec::is_empty) || candidate.iter().all(Vec::is_empty) {
            alone.push(key);
            continue;
        }
        let horizon =
            baseline.iter().chain(&candidate).flatten().map(|run| run.horizon_ms).fold(f64::INFINITY, f64::min);
        cells.push(Cell { key, horizon, baseline, candidate });
    }

    let units = blocks.len();
    let whole: Vec<usize> = (0..units).collect();
    let better = |(baseline, candidate): (f64, f64)| {
        if more { ratio(candidate, baseline) } else { ratio(baseline, candidate) }
    };
    let faster = |(baseline, candidate): (f64, f64)| ratio(baseline, candidate);
    let is_time = matches!(metric, "tvc_ms" | "rmst_ms");
    let metric_of_runs = if metric == "rmst_ms" { "tvc_ms" } else { metric };

    let restricted = |cells: &[&Cell]| -> Option<Restricted> {
        let mean = |chosen: &[usize], of: fn((f64, f64)) -> f64| -> Option<f64> {
            let each: Option<Vec<f64>> = cells.iter().map(|cell| cell.restricted(chosen).map(of)).collect();
            each.filter(|each| !each.is_empty()).map(|each| crate::describe::mean(&each))
        };
        Some(Restricted {
            horizon_ms: cells.iter().map(|cell| cell.horizon).sum::<f64>() / cells.len() as f64,
            baseline_ms: mean(&whole, |both| both.0)?,
            candidate_ms: mean(&whole, |both| both.1)?,
            speedup: bootstrap
                .bca(units, |chosen| geometric(cells.iter().copied(), |cell| cell.restricted(chosen).and_then(faster))),
            saved_ms: bootstrap.bca(units, |chosen| mean(chosen, |both| both.0 - both.1)),
        })
    };

    let of_task = |side: &[&'a RunRecord], key: &TaskKey| {
        Side::of(side.iter().copied().filter(|run| TaskKey::of(run) == *key), metric_of_runs, bootstrap)
    };
    let tasks = cells
        .iter()
        .map(|cell| TaskComparison {
            key: cell.key.clone(),
            baseline: of_task(&sides[0], &cell.key),
            candidate: of_task(&sides[1], &cell.key),
            speedup: bootstrap.percentile(units, |chosen| cell.medians(chosen, metric_of_runs).and_then(better)),
            restricted: is_time.then(|| restricted(&[cell])).flatten(),
        })
        .collect();
    // Of the tasks that nobody ever got right, or only one arm did, there is no ratio. The decision looks at them.
    let measured: Vec<&Cell> = cells.iter().filter(|cell| cell.medians(&whole, metric_of_runs).is_some()).collect();
    let paid: Vec<&Cell> = cells.iter().filter(|cell| cell.costs(&whole).is_some()).collect();
    let in_common = |side: &[&'a RunRecord]| {
        Side::of(side.iter().copied().filter(|run| !alone.contains(&TaskKey::of(run))), metric_of_runs, bootstrap)
    };
    Ok(Comparison {
        metric: metric.to_owned(),
        more_is_better: more,
        dataset,
        blocks: units,
        baseline: in_common(&sides[0]),
        candidate: in_common(&sides[1]),
        tasks,
        speedup: bootstrap.percentile(units, |chosen| {
            geometric(measured.iter().copied(), |cell| cell.medians(chosen, metric_of_runs).and_then(better))
        }),
        restricted: is_time.then(|| restricted(&cells.iter().collect::<Vec<_>>())).flatten(),
        cost_ratio: bootstrap.bca(units, |chosen| {
            geometric(paid.iter().copied(), |cell| {
                cell.costs(chosen).and_then(|(baseline, candidate)| ratio(candidate, baseline))
            })
        }),
        alone,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::run::example;
    use proptest::prelude::*;

    fn bootstrap() -> Bootstrap {
        Bootstrap { resamples: 500, ..Bootstrap::default() }
    }

    fn runs(arm: &str, task: &str, times: &[f64]) -> Vec<RunRecord> {
        let one = |(block, time): (usize, &f64)| RunRecord {
            task: Some(task.into()),
            block: block as u32,
            horizon_ms: 100.0,
            ..example(arm, *time)
        };
        times.iter().enumerate().map(one).collect()
    }

    #[test]
    fn the_mean_of_the_tasks_is_the_geometric_one() {
        // Twice as fast in one task and half as fast in the other is as fast. The plain mean would say 1.25.
        let baseline = [runs("A", "one", &[20.0; 6]), runs("A", "two", &[40.0; 6])].concat();
        let candidate = [runs("C", "one", &[10.0; 6]), runs("C", "two", &[80.0; 6])].concat();
        let found = compare(&baseline, &candidate, "tvc_ms", None, &bootstrap()).unwrap();
        assert_eq!(found.tasks.iter().map(|task| task.speedup.unwrap().estimate).collect::<Vec<_>>(), [2.0, 0.5]);
        assert!((found.speedup.unwrap().estimate - 1.0).abs() < 1e-12);
        assert_eq!((found.blocks, found.baseline.runs), (6, 12));
    }

    #[test]
    fn the_example_of_the_plan() {
        // 31 minutes against 12 minutes and 40 seconds.
        let found = compare(
            &runs("A", "one", &[1860.0; 5])
                .into_iter()
                .map(|run| RunRecord { horizon_ms: 1e4, ..run })
                .collect::<Vec<_>>(),
            &runs("C", "one", &[760.0; 5])
                .into_iter()
                .map(|run| RunRecord { horizon_ms: 1e4, ..run })
                .collect::<Vec<_>>(),
            "tvc_ms",
            None,
            &bootstrap(),
        )
        .unwrap();
        let speedup = found.speedup.unwrap();
        assert!((speedup.estimate - 2.447).abs() < 1e-3);
        assert!((found.improvement(speedup).estimate - 0.591).abs() < 1e-3);
    }

    #[test]
    fn failing_fast_does_not_help() {
        let baseline = runs("A", "one", &[50.0; 8]);
        let mut candidate = runs("C", "one", &[40.0; 8]);
        for run in &mut candidate[..4] {
            run.outcome = Outcome::Rejected { failed: vec!["tests".into()] };
            run.tvc_ms = None;
        }
        let found = compare(&baseline, &candidate, "tvc_ms", None, &bootstrap()).unwrap();
        // The medians say that it is faster, and the restricted mean that it is not: (40 + 100) / 2 = 70.
        assert_eq!(found.speedup.unwrap().estimate, 1.25);
        let restricted = found.restricted.unwrap();
        assert_eq!((restricted.baseline_ms, restricted.candidate_ms), (50.0, 70.0));
        assert!((restricted.speedup.unwrap().estimate - 50.0 / 70.0).abs() < 1e-12);
        assert_eq!(restricted.saved_ms.unwrap().estimate, -20.0);
        assert_eq!((found.candidate.runs, found.candidate.accepted), (8, 4));
    }

    #[test]
    fn a_horizon_is_the_same_for_both() {
        let baseline = runs("A", "one", &[50.0, 50.0]);
        let mut candidate = runs("C", "one", &[30.0, 60.0]);
        for run in &mut candidate {
            run.horizon_ms = 55.0;
        }
        // The one that took 60 did not make it in 55.
        let found = compare(&baseline, &candidate, "tvc_ms", None, &bootstrap()).unwrap();
        let restricted = found.restricted.unwrap();
        assert_eq!((restricted.horizon_ms, restricted.candidate_ms), (55.0, 42.5));
    }

    #[test]
    fn the_restricted_mean_is_correct_with_censoring() {
        use Ended::{Censored, Never, Succeeded};
        assert_eq!(restricted_mean(&[Succeeded(2.0), Succeeded(4.0), Never, Succeeded(20.0)], 10.0), Some(6.5));
        // By hand: 4 are watched. 1 succeeds at 2 (3/4 wait), 1 leaves at 3, 1 of 2 succeeds at 6 (3/8 wait).
        // 2 + 4 x 3/4 + 4 x 3/8 = 6.5. Whoever threw the one at 3 away would say 6, and as a failure 7.
        let watched = [Succeeded(2.0), Censored(3.0), Succeeded(6.0), Never];
        assert_eq!(restricted_mean(&watched, 10.0), Some(6.5));
        // Whoever leaves at the instant of a success was still there.
        assert_eq!(restricted_mean(&[Censored(5.0), Succeeded(5.0), Never, Never], 9.0), Some(8.0));
        // Nobody knows what happens after the last one leaves.
        assert_eq!(restricted_mean(&[Succeeded(1.0), Censored(5.0)], 10.0), None);
        assert_eq!(restricted_mean(&[Succeeded(1.0), Censored(5.0)], 5.0), Some(3.0));
        assert_eq!(restricted_mean(&[], 5.0), None);
        assert_eq!(restricted_mean(&[Succeeded(f64::NAN)], 5.0), None);
    }

    #[test]
    fn what_cannot_be_compared_is_counted_and_left_out() {
        let baseline = [runs("A", "one", &[10.0; 5]), runs("A", "only here", &[1.0; 5])].concat();
        let mut candidate = runs("C", "one", &[10.0, 10.0, 10.0, 10.0, 0.001]);
        candidate[4].problems.push("another model".into());
        candidate[3].outcome = Outcome::Stopped { why: "Ctrl-C".into() };
        let found = compare(&baseline, &candidate, "tvc_ms", None, &bootstrap()).unwrap();
        let side = &found.candidate;
        assert_eq!((side.runs, side.invalid, side.stopped), (3, 1, 1));
        assert_eq!(found.speedup.unwrap().estimate, 1.0);
        assert_eq!(found.alone.len(), 1);
        assert_eq!(found.alone[0].to_string(), "only here");
        assert_eq!(found.baseline.runs, 5);
    }

    #[test]
    fn real_and_simulated_are_never_mixed() {
        let baseline = runs("A", "one", &[10.0; 5]);
        let mut candidate = runs("C", "one", &[10.0; 5]);
        candidate[2].dataset = Dataset::Real;
        let mixed = compare(&baseline, &candidate, "tvc_ms", None, &bootstrap());
        assert_eq!(mixed, Err(Error::MixedDatasets(Dataset::Demo, Dataset::Real)));
        assert!(compare(&baseline, &baseline, "tvc_ms", None, &bootstrap()).unwrap_err().to_string().contains("twice"));
    }

    #[test]
    fn what_more_means_is_in_the_unit() {
        for (metric, better) in [
            ("tvc_ms", Some(false)),
            ("ttft_ms_p95", Some(false)),
            ("cost_per_accepted_usd", Some(false)),
            ("tokens_per_accepted", Some(false)),
            ("tps_peak_10s", Some(true)),
            ("input_tps", Some(true)),
            ("goodput_per_h", Some(true)),
            ("cache_share", None),
            ("agents", None),
        ] {
            assert_eq!(more_is_better(metric), better, "{metric}");
        }
        let one = runs("A", "one", &[10.0; 3]);
        assert_eq!(compare(&one, [], "agents", None, &bootstrap()), Err(Error::Direction("agents".into())));
    }

    #[test]
    fn a_failure_costs_too() {
        let mut candidate = runs("C", "one", &[10.0; 4]);
        for run in &mut candidate {
            run.cost_usd = Observed::Known(1.0);
        }
        candidate[0].outcome = Outcome::TimedOut;
        candidate[1].outcome = Outcome::TimedOut;
        assert_eq!(cost_per_accepted(&candidate.iter().collect::<Vec<_>>()), Observed::Known(2.0));
        candidate[1].cost_usd = Observed::unknown("it was killed");
        assert!(cost_per_accepted(&candidate.iter().collect::<Vec<_>>()).value().is_none());
    }

    proptest! {
        #[test]
        fn without_censoring_it_is_the_plain_mean(times in prop::collection::vec(0.0..200.0_f64, 1..30)) {
            let tries: Vec<_> = times.iter().map(|&time| Ended::Succeeded(time)).collect();
            let plain = times.iter().map(|time| time.min(100.0)).sum::<f64>() / times.len() as f64;
            prop_assert!((restricted_mean(&tries, 100.0).unwrap() - plain).abs() < 1e-9);
        }

        #[test]
        fn turning_the_arms_around_turns_the_ratio_around(
            one in prop::collection::vec(1.0..99.0_f64, 5), two in prop::collection::vec(1.0..99.0_f64, 5),
        ) {
            let few = Bootstrap { resamples: 100, ..bootstrap() };
            let (a, b) = (runs("A", "t", &one), runs("B", "t", &two));
            let there = compare(&a, &b, "tvc_ms", None, &few).unwrap().speedup.unwrap();
            let back = compare(&b, &a, "tvc_ms", None, &few).unwrap().speedup.unwrap().map(|ratio| 1.0 / ratio);
            prop_assert!((there.estimate - back.estimate).abs() < 1e-9 * there.estimate);
            prop_assert!((there.low - back.low).abs() < 0.1 * there.low);
        }
    }
}
