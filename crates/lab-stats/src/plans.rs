//! Whether two arms went about the work in the same way.
//!
//! Claude Code chooses how many agents it launches. If it launched six with the baseline and twelve with the
//! candidate, a better time can come from the plan and not from what was changed, and nobody who only sees the times can
//! tell. This never changes a verdict: it is something that whoever decides has to read.
//!
//! It is the distributions that are compared and not only their middles, task by task, with the statistic of Cramér and
//! von Mises. How surprising it is comes from dealing the runs of each task to both arms again, many times.

use crate::compare::{TaskKey, compare, value};
use crate::decide::FEWEST_BLOCKS;
use crate::describe::Summary;
use crate::interval::{Bootstrap, Interval, shared_confidence};
use crate::rng::Rng;
use lab_core::experiment::Metrics;
use lab_core::run::RunRecord;
use lab_core::say::{many, number, times};
use lab_core::{Observed, TaskId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// What says how a run went about its work: how many agents it launched, and how many times it asked the model.
pub const METRICS: [&str; 2] = ["agents", "requests"];
/// What says that there is a plan at all.
const AGENTS: &str = METRICS[0];
/// How many times the runs are dealt again, at most.
const DEALS: u32 = 2_000;

/// How two arms went about the work, in their accepted runs of the tasks that both did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plans {
    /// Whether some number of these is surely not the same in both.
    pub differ: bool,
    /// Each number.
    pub numbers: Vec<Planned>,
    /// How many times better the candidate is, only among runs of the same task with the same number of agents. Claude
    /// chose that number after the arm was given, so this explains and does not prove.
    pub same_agents: Observed<Interval>,
    /// How many runs of the baseline and of the candidate are in that.
    pub same_agents_runs: (usize, usize),
}

/// One number of the plan, in both arms.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Planned {
    /// Its name in `docs/metrics.md`.
    pub metric: String,
    /// In the baseline. Nothing if nobody knows it.
    pub baseline: Option<Summary>,
    /// In the candidate.
    pub candidate: Option<Summary>,
    /// How often two arms that are the same differ by as much as these, or by more. Unknown with too few runs.
    pub chance: Observed<f64>,
    /// Whether that is seldom enough to say that they are not the same.
    pub differs: bool,
}

/// Compares how both arms went about the work. Nothing if no run says anything about agents, as with a program that is
/// not Claude Code.
pub fn plans(
    baseline: &[&RunRecord],
    candidate: &[&RunRecord],
    metrics: &Metrics,
    bootstrap: &Bootstrap,
) -> Option<Plans> {
    if !baseline.iter().chain(candidate).any(|run| run.metrics.contains_key(AGENTS)) {
        return None;
    }
    // A run that failed was cut in the middle of its plan, and is not in the times either.
    let accepted = |runs: &[&'_ RunRecord]| -> Vec<RunRecord> {
        runs.iter().filter(|run| run.valid() && run.outcome.accepted()).map(|run| (*run).clone()).collect()
    };
    let sides = [accepted(baseline), accepted(candidate)];
    let confidence = shared_confidence(bootstrap.confidence, METRICS.len());
    let numbers: Vec<Planned> = METRICS.iter().map(|metric| planned(&sides, metric, confidence, bootstrap)).collect();
    let (same_agents, same_agents_runs) = same_agents(&sides, metrics, bootstrap);
    Some(Plans { differ: numbers.iter().any(|one| one.differs), numbers, same_agents, same_agents_runs })
}

fn finite(run: &RunRecord, metric: &str) -> Option<f64> {
    value(run, metric).value().copied().filter(|one| one.is_finite())
}

fn planned(sides: &[Vec<RunRecord>; 2], metric: &str, confidence: f64, bootstrap: &Bootstrap) -> Planned {
    let mut tasks = BTreeMap::<TaskKey, [Vec<f64>; 2]>::new();
    for (side, runs) in sides.iter().enumerate() {
        for run in runs {
            if let Some(value) = finite(run, metric) {
                tasks.entry(TaskKey::of(run)).or_default()[side].push(value);
            }
        }
    }
    tasks.retain(|_, both| both.iter().all(|side| !side.is_empty()));
    let of = |side: usize| Summary::of(&tasks.values().flat_map(|both| both[side].iter().copied()).collect::<Vec<_>>());
    let chance = chance(&tasks.values().collect::<Vec<_>>(), 1.0 - confidence, bootstrap);
    Planned {
        metric: metric.to_owned(),
        baseline: of(0),
        candidate: of(1),
        differs: chance.value().is_some_and(|chance| *chance <= 1.0 - confidence),
        chance,
    }
}

/// How often the runs of each task, dealt again to both arms, are as far from each other as they are.
fn chance(tasks: &[&[Vec<f64>; 2]], seldom: f64, bootstrap: &Bootstrap) -> Observed<f64> {
    if tasks.is_empty() {
        return Observed::unknown("no task has runs of both arms that say it");
    }
    // The least that can come out: this deal, or the same with the arms the other way round.
    let deals: f64 = tasks.iter().map(|[one, other]| ways(one.len(), other.len())).product();
    if 2.0 / deals > seldom {
        return Observed::unknown("there are too few runs to tell");
    }
    let mut dealt: Vec<Dealt> = tasks.iter().map(|both| Dealt::of(both)).collect();
    let apart = |dealt: &[Dealt]| dealt.iter().map(Dealt::apart).sum::<f64>();
    let seen = apart(&dealt);
    let mut rng = Rng::part(bootstrap.seed, 7);
    let rounds = DEALS.min(bootstrap.resamples.max(1));
    let mut as_far = 0_u32;
    for _ in 0..rounds {
        dealt.iter_mut().for_each(|one| rng.shuffle(&mut one.of_candidate));
        // What is the same but for the last digit is the same.
        as_far += u32::from(apart(&dealt) >= seen * (1.0 - 1e-9));
    }
    Observed::Known(f64::from(as_far + 1) / f64::from(rounds + 1))
}

/// In how many ways so many runs can be dealt to two arms.
fn ways(one: usize, other: usize) -> f64 {
    (1..=one.min(other)).map(|n| (one.max(other) + n) as f64 / n as f64).product()
}

/// The runs of one task, from the smallest number to the largest, and whose each one is.
struct Dealt {
    values: Vec<f64>,
    of_candidate: Vec<bool>,
    /// How many are of the baseline and of the candidate.
    sizes: [f64; 2],
}

impl Dealt {
    fn of([one, other]: &[Vec<f64>; 2]) -> Self {
        let mut all: Vec<(f64, bool)> =
            one.iter().map(|value| (*value, false)).chain(other.iter().map(|value| (*value, true))).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (values, of_candidate) = all.into_iter().unzip();
        Self { values, of_candidate, sizes: [one.len() as f64, other.len() as f64] }
    }

    /// The statistic of Cramér and von Mises, for two samples with ties: how far one distribution is from the other, at
    /// each run.
    fn apart(&self) -> f64 {
        let [baseline, candidate] = self.sizes;
        let (mut below, mut sum, mut since) = ([0.0, 0.0], 0.0, 0);
        for (at, value) in self.values.iter().enumerate() {
            below[usize::from(self.of_candidate[at])] += 1.0;
            // Those that are the same go by together.
            if self.values.get(at + 1).is_none_or(|next| next != value) {
                let far: f64 = below[0] / baseline - below[1] / candidate;
                sum += (at + 1 - since) as f64 * far * far;
                since = at + 1;
            }
        }
        sum * baseline * candidate / (baseline + candidate).powi(2)
    }
}

/// The candidate against the baseline, where both launched as many agents in the same task.
fn same_agents(
    sides: &[Vec<RunRecord>; 2],
    metrics: &Metrics,
    bootstrap: &Bootstrap,
) -> (Observed<Interval>, (usize, usize)) {
    let by_agents = |runs: &[RunRecord]| -> Vec<RunRecord> {
        let one = |run: &RunRecord| {
            let agents = finite(run, AGENTS)?;
            let task = run.task.as_ref().map_or("the command", TaskId::as_str);
            Some(RunRecord { task: Some(format!("{task} with {agents} agents").as_str().into()), ..run.clone() })
        };
        runs.iter().filter_map(one).collect()
    };
    let [mut baseline, mut candidate] = [by_agents(&sides[0]), by_agents(&sides[1])];
    let keys = |runs: &[RunRecord]| runs.iter().map(TaskKey::of).collect::<BTreeSet<_>>();
    let both: BTreeSet<TaskKey> = keys(&baseline).intersection(&keys(&candidate)).cloned().collect();
    for side in [&mut baseline, &mut candidate] {
        side.retain(|run| both.contains(&TaskKey::of(run)));
    }
    let runs = (baseline.len(), candidate.len());
    let blocks = |runs: &[RunRecord]| runs.iter().map(|run| run.block).collect::<BTreeSet<_>>().len();
    let fewest = blocks(&baseline).min(blocks(&candidate));
    if fewest < FEWEST_BLOCKS {
        let why = format!("those are in {fewest} blocks of one arm, and an interval needs {FEWEST_BLOCKS}");
        return (Observed::unknown(why), runs);
    }
    let found = compare(&baseline, &candidate, &metrics.primary, metrics.more_is_better, bootstrap);
    let speedup = found.ok().and_then(|found| found.speedup);
    (Observed::from_option(speedup, "they are too few in some task for an interval"), runs)
}

impl Plans {
    /// What whoever decides has to read. Nothing if there is no sign that the plans were not the same.
    pub fn warning(&self) -> Option<String> {
        if !self.differ {
            let few = self.numbers.iter().find(|one| one.metric == AGENTS && one.chance.value().is_none())?;
            let Observed::Unknown(why) = &few.chance else { return None };
            return Some(format!("nobody knows whether both arms worked with as many agents: {why}"));
        }
        let all: Vec<String> = self.numbers.iter().filter(|one| one.differs).map(Planned::say).collect();
        let (baseline, candidate) = self.same_agents_runs;
        let same = match &self.same_agents {
            Observed::Known(one) | Observed::Estimated { value: one, .. } => format!(
                "Among the runs with the same number of agents, {baseline} of the baseline and {candidate} of the \
                 candidate, it is {} as good (from {} to {})",
                times(one.estimate),
                times(one.low),
                times(one.high)
            ),
            Observed::Unknown(why) => format!(
                "There are not enough runs with the same number of agents to compare only those, {baseline} of the \
                 baseline and {candidate} of the candidate: {why}"
            ),
        };
        Some(format!(
            "the plans were not the same: {}. Claude chooses them, so some of the difference can be of the plan and not \
             of what was changed. {same}",
            all.join("; ")
        ))
    }
}

impl Planned {
    /// Both arms, in a few words.
    fn say(&self) -> String {
        let of = |side: &Option<Summary>| match side {
            Some(one) => {
                let [median, min, max] = [one.median, one.min, one.max].map(|value| number(&self.metric, value));
                format!("{median} (from {min} to {max}, in {})", many(one.n, "run"))
            }
            None => "unknown".to_owned(),
        };
        format!(
            "`{}` {} with the baseline and {} with the candidate",
            self.metric,
            of(&self.baseline),
            of(&self.candidate)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::run::{Outcome, example};

    fn bootstrap() -> Bootstrap {
        Bootstrap { resamples: 1_000, ..Bootstrap::default() }
    }

    fn metrics() -> Metrics {
        Metrics { primary: "tvc_ms".into(), secondary: Vec::new(), more_is_better: None }
    }

    /// One run in each block, with so many agents, that takes so long.
    fn runs(arm: &str, all: &[(f64, f64)]) -> Vec<RunRecord> {
        let one = |(block, (agents, time)): (usize, &(f64, f64))| {
            let mut run = RunRecord { task: Some("one".into()), block: block as u32, ..example(arm, *time) };
            run.metrics.insert("agents".into(), Observed::Known(*agents));
            run.metrics.insert("requests".into(), Observed::Known(20.0));
            run
        };
        all.iter().enumerate().map(one).collect()
    }

    fn found(baseline: &[RunRecord], candidate: &[RunRecord]) -> Option<Plans> {
        plans(&baseline.iter().collect::<Vec<_>>(), &candidate.iter().collect::<Vec<_>>(), &metrics(), &bootstrap())
    }

    #[test]
    fn a_known_statistic() {
        // By hand: at 1 they are 1 and 0, at 2 they are 1 and 1/2, at 3 both are 1. So 1 + 1/4, times 1 * 2 / 9.
        let apart = Dealt::of(&[vec![1.0], vec![2.0, 3.0]]).apart();
        assert!((apart - 1.25 * 2.0 / 9.0).abs() < 1e-12, "{apart}");
        assert_eq!(Dealt::of(&[vec![4.0, 4.0], vec![4.0]]).apart(), 0.0);
        assert_eq!([ways(5, 5), ways(3, 3), ways(1, 4)], [252.0, 20.0, 5.0]);
    }

    #[test]
    fn a_faster_arm_that_launched_more_agents_is_said() {
        // With as many agents both take the same: all that is gained is of the plan.
        let time = |agents: f64| 600.0 / agents;
        let of = |all: &[f64]| all.iter().map(|agents| (*agents, time(*agents))).collect::<Vec<_>>();
        let baseline = runs("A", &of(&[2.0, 2.0, 3.0, 2.0, 3.0, 2.0, 3.0, 2.0, 3.0, 3.0]));
        let candidate = runs("C", &of(&[3.0, 6.0, 3.0, 6.0, 3.0, 6.0, 3.0, 6.0, 3.0, 6.0]));
        let plans = found(&baseline, &candidate).unwrap();
        assert!(plans.differ && plans.numbers[0].differs && !plans.numbers[1].differs, "{plans:?}");
        assert_eq!(plans.same_agents_runs, (5, 5));
        let same = plans.same_agents.value().unwrap();
        assert!((same.estimate - 1.0).abs() < 1e-12, "{same:?}");
        let said = plans.warning().unwrap();
        assert!(said.starts_with("the plans were not the same: `agents` 2.5 (from 2 to 3, in 10 runs)"), "{said}");
        assert!(said.contains("5 of the baseline and 5 of the candidate, it is 1.00x as good"), "{said}");
        assert!(!said.contains("`requests`"), "{said}");
    }

    #[test]
    fn when_no_runs_are_alike_that_is_said_too() {
        let plans = found(&runs("A", &[(2.0, 9.0); 6]), &runs("C", &[(8.0, 3.0); 6])).unwrap();
        assert!(plans.differ && plans.same_agents.value().is_none());
        assert!(plans.warning().unwrap().contains("not enough runs with the same number of agents"));
    }

    #[test]
    fn the_same_middle_with_another_spread_is_another_plan() {
        let baseline = runs("A", &[(5.0, 9.0); 20]);
        let candidate: Vec<_> = (0..20).map(|n| (if n % 2 == 0 { 1.0 } else { 9.0 }, 9.0)).collect();
        assert!(found(&baseline, &runs("C", &candidate)).unwrap().differ);
    }

    #[test]
    fn what_is_the_same_gives_no_warning_and_few_runs_say_so() {
        let mixed = [(2.0, 9.0), (3.0, 8.0), (2.0, 7.0), (4.0, 9.0), (3.0, 9.0), (2.0, 8.0)];
        let same = found(&runs("A", &mixed), &runs("C", &mixed)).unwrap();
        assert!(!same.differ && same.warning().is_none(), "{same:?}");
        let few = found(&runs("A", &mixed[..3]), &runs("C", &[(9.0, 1.0); 3])).unwrap();
        assert!(!few.differ && few.warning().unwrap().contains("too few runs"), "{few:?}");
    }

    #[test]
    fn different_tasks_are_no_different_plans() {
        // One task wants many agents and the other one few, and one arm ran the first one more often.
        let of = |arm: &str, large: usize, small: usize| {
            let mut all = runs(arm, &[(20.0, 9.0); 12][..large]);
            let mut others = runs(arm, &[(1.0, 9.0); 12][..small]);
            others.iter_mut().for_each(|run| run.task = Some("two".into()));
            all.append(&mut others);
            all
        };
        let plans = found(&of("A", 12, 4), &of("C", 4, 12)).unwrap();
        assert!(!plans.differ, "{plans:?}");
    }

    #[test]
    fn failures_and_programs_are_in_no_plan() {
        let programs: Vec<RunRecord> = (0..6).map(|_| example("A", 1.0)).collect();
        assert_eq!(found(&programs, &programs), None);
        let mut candidate = runs("C", &[(9.0, 1.0); 6]);
        candidate.iter_mut().for_each(|run| run.outcome = Outcome::TimedOut);
        let plans = found(&runs("A", &[(2.0, 1.0); 6]), &candidate).unwrap();
        assert!(!plans.differ && plans.numbers[0].candidate.is_none(), "{plans:?}");
    }
}
