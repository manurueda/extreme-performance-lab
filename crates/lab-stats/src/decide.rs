//! Whether to adopt, to reject, or to go on measuring.
//!
//! What would convince us was written in the experiment before the first run ([`Decision`]), and here it is only
//! applied. To adopt, everything has to hold: the work is not worse, no critical check fails that the baseline passes,
//! the whole interval of the improvement is beyond what was asked, and an accepted task does not cost too much. One
//! thing that is surely broken is enough to reject. Whatever is not sure is not enough, and the answer says how much
//! is missing.
//!
//! It is one baseline against one candidate. Whoever tries many candidates and keeps the best one has to ask for more
//! confidence: see [`crate::interval::shared_confidence`].

use crate::compare::{Comparison, Side, TaskKey, compare};
use crate::design::Pilot;
use crate::interval::{Bootstrap, Interval, newcombe};
use crate::plans::{Plans, plans};
use crate::{Error, input};
use lab_core::experiment::{Decision, Metrics};
use lab_core::run::{Dataset, Outcome, RunRecord};
use lab_core::say::time;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// With fewer blocks than this, what is drawn again from them is nearly always the same, and an interval would look
/// surer than it is.
pub const FEWEST_BLOCKS: usize = 5;

/// How often a result has to come out, if it is real, when we say how many blocks are needed.
const POWER: f64 = 0.8;

/// What to do with a candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// Everything that was asked holds. A person still has to approve it.
    Adopt,
    /// Something that was asked surely does not hold.
    Reject,
    /// These runs cannot tell.
    NotEnough,
}

impl std::fmt::Display for Answer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.pad(match self {
            Self::Adopt => "adopt",
            Self::Reject => "reject",
            Self::NotEnough => "not enough",
        })
    }
}

/// What a reason is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum About {
    /// Whether there is enough to compare.
    Data,
    /// The rate of accepted work.
    Quality,
    /// Security, integrity: what no run may fail.
    CriticalChecks,
    /// The primary metric.
    Improvement,
    /// The time to a right result, with the failures inside.
    Failures,
    /// What an accepted task costs.
    Cost,
}

/// Whether something that was asked holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Holds {
    /// It does.
    Yes,
    /// It does not.
    No,
    /// These runs cannot tell.
    Unsure,
}

/// One of the things that were asked, and what the runs say about it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reason {
    /// What it is about.
    pub about: About,
    /// Whether it holds.
    pub holds: Holds,
    /// The numbers, in words.
    pub why: String,
}

/// The answer, with every reason and number behind it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Verdict {
    /// What to do.
    pub answer: Answer,
    /// Everything that was asked, whether it holds or not.
    pub reasons: Vec<Reason>,
    /// The improvement of the primary metric, as a part of the baseline.
    pub improvement: Option<Interval>,
    /// The rate of accepted work of the candidate, minus the one of the baseline.
    pub quality: Option<Interval>,
    /// All the numbers, task by task.
    pub comparison: Comparison,
    /// Whether both arms went about the work in the same way. Nothing if nobody launches agents. It decides nothing, and
    /// what it warns of is the first of the notes.
    #[serde(default)]
    pub plans: Option<Plans>,
    /// What whoever reads the answer has to know.
    pub notes: Vec<String>,
}

/// Applies what was decided before measuring to the runs of two arms.
pub fn decide<'a>(
    baseline: impl IntoIterator<Item = &'a RunRecord>,
    candidate: impl IntoIterator<Item = &'a RunRecord>,
    metrics: &Metrics,
    decision: &Decision,
    bootstrap: &Bootstrap,
) -> Result<Verdict, Error> {
    if !(decision.confidence > 0.0 && decision.confidence < 1.0) {
        return Err(input(format!("a confidence of {} is none", decision.confidence)));
    }
    let bootstrap = bootstrap.with_confidence(decision.confidence);
    let baseline: Vec<_> = baseline.into_iter().collect();
    let candidate: Vec<_> = candidate.into_iter().collect();
    let runs = || baseline.iter().chain(&candidate).copied();
    let found = compare(
        baseline.iter().copied(),
        candidate.iter().copied(),
        &metrics.primary,
        metrics.more_is_better,
        &bootstrap,
    )?;

    let mut reasons = Vec::new();
    let mut say = |about, holds, why: String| reasons.push(Reason { about, holds, why });

    data(&found, &mut say);
    let both = (&found.baseline, &found.candidate);
    let quality = quality(both, decision, &mut say);
    critical(&baseline, &candidate, decision, &mut say);
    let improvement = improvement(&found, decision, &mut say);
    failures(&found, &mut say);
    cost(&found, runs().any(|run| run.task.is_some()), decision, &mut say);

    let any = |holds| reasons.iter().any(|reason| reason.holds == holds);
    let answer = if any(Holds::No) {
        Answer::Reject
    } else if any(Holds::Unsure) {
        Answer::NotEnough
    } else {
        Answer::Adopt
    };
    let plans = plans(&baseline, &candidate, metrics, &bootstrap);
    let warning = plans.as_ref().and_then(Plans::warning);
    let notes = warning.into_iter().chain(notes(&found, runs())).collect();
    Ok(Verdict { answer, reasons, improvement, quality, comparison: found, plans, notes })
}

/// A number from 0 to 1 as people read it.
fn percent(share: f64) -> String {
    format!("{:.1}%", share * 100.0)
}

fn between(interval: &Interval, show: impl Fn(f64) -> String) -> String {
    let (estimate, low, high) = (show(interval.estimate), show(interval.low), show(interval.high));
    format!("{estimate} (from {low} to {high}, at {})", percent(interval.confidence))
}

fn list(keys: &[TaskKey]) -> String {
    keys.iter().map(TaskKey::to_string).collect::<Vec<_>>().join("; ")
}

/// Whether both arms did the same, and often enough.
fn data(found: &Comparison, say: &mut impl FnMut(About, Holds, String)) {
    let (enough, blocks) = (found.blocks >= FEWEST_BLOCKS, found.blocks);
    let needs = if enough { "" } else { ", and an interval needs 5" };
    say(
        About::Data,
        if enough { Holds::Yes } else { Holds::Unsure },
        format!("blocks with runs that count: {blocks}{needs}"),
    );
    if found.tasks.is_empty() {
        say(About::Data, Holds::Unsure, "there is nothing that both arms did".to_owned());
    }
    if !found.alone.is_empty() {
        let which = list(&found.alone);
        say(About::Data, Holds::Unsure, format!("only one arm has runs that count of: {which}"));
    }
    for (arm, side) in [("baseline", &found.baseline), ("candidate", &found.candidate)] {
        if side.unmeasured > 0 {
            let (some, all, metric) = (side.unmeasured, side.accepted, &found.metric);
            say(
                About::Data,
                Holds::Unsure,
                format!("{some} of {all} accepted runs of the {arm} do not say `{metric}`"),
            );
        }
    }
}

/// Whether the rate of accepted work is not worse by more than the margin.
fn quality(
    (baseline, candidate): (&Side, &Side),
    decision: &Decision,
    say: &mut impl FnMut(About, Holds, String),
) -> Option<Interval> {
    let rate = |side: &Side| (side.accepted as u64, side.runs as u64);
    let difference = newcombe(rate(candidate), rate(baseline), decision.confidence)?;
    let margin = decision.quality_margin;
    let holds = if difference.low > -margin {
        Holds::Yes
    } else if difference.high < -margin {
        Holds::No
    } else {
        Holds::Unsure
    };
    let mut why = format!(
        "accepted: {} of {} against {} of {} of the baseline. The difference is {}, and it may be {} worse",
        candidate.accepted,
        candidate.runs,
        baseline.accepted,
        baseline.runs,
        between(&difference, percent),
        percent(margin)
    );
    if holds == Holds::Unsure {
        let rate = candidate.accepted as f64 / candidate.runs as f64;
        let as_good = baseline.accepted as f64 / baseline.runs as f64;
        let needed = crate::design::runs_to_show_quality(as_good, margin, decision.confidence);
        if let Some(needed) = needed.filter(|_| rate + margin > as_good) {
            why += &format!(". To show that takes about {needed} runs of each arm, if both are equally good");
        }
    }
    say(About::Quality, holds, why);
    Some(difference)
}

/// Whether the candidate passes every critical check that the baseline passes.
fn critical(
    baseline: &[&RunRecord],
    candidate: &[&RunRecord],
    decision: &Decision,
    say: &mut impl FnMut(About, Holds, String),
) {
    // What the experiment names is critical in every task. What a task names, in that one.
    let of_tasks = baseline.iter().chain(candidate).flat_map(|run| &run.critical);
    let all: BTreeSet<&String> = decision.critical_checks.iter().chain(of_tasks).collect();
    for check in all {
        let everywhere = decision.critical_checks.contains(check);
        let asked = |run: &RunRecord| everywhere || run.critical.contains(check);
        let fails = |run: &RunRecord| {
            asked(run) && matches!(&run.outcome, Outcome::Rejected { failed } if failed.contains(check))
        };
        // Only a run that was delivered went through the checks.
        let checked = |run: &RunRecord| matches!(run.outcome, Outcome::Accepted | Outcome::Rejected { .. });
        let failed: Vec<_> = candidate.iter().filter(|run| run.valid() && fails(run)).collect();
        let keys: BTreeSet<_> = failed.iter().map(|run| TaskKey::of(run)).collect();
        let mut broken = Vec::new();
        let mut unknown = Vec::new();
        let mut both = Vec::new();
        for key in keys {
            let mut before =
                baseline.iter().filter(|run| run.valid() && checked(run) && TaskKey::of(run) == key).peekable();
            if before.peek().is_none() {
                unknown.push(key);
            } else if before.any(|run| fails(run)) {
                both.push(key);
            } else {
                broken.push(key);
            }
        }
        if !broken.is_empty() {
            let (times, which) = (failed.len(), list(&broken));
            say(
                About::CriticalChecks,
                Holds::No,
                format!("`{check}` fails in {times} runs, and the baseline passes it: {which}"),
            );
        } else if !unknown.is_empty() {
            let which = list(&unknown);
            say(
                About::CriticalChecks,
                Holds::Unsure,
                format!("`{check}` fails, and no run of the baseline got that far: {which}"),
            );
        } else if !both.is_empty() {
            let which = list(&both);
            say(About::CriticalChecks, Holds::Yes, format!("`{check}` fails, and with the baseline too: {which}"));
        } else {
            let times = candidate.iter().filter(|run| run.valid() && asked(run) && checked(run)).count();
            let holds = if times > 0 { Holds::Yes } else { Holds::Unsure };
            say(
                About::CriticalChecks,
                holds,
                format!("`{check}` fails in none of the runs that got to the checks: {times}"),
            );
        }
    }
}

/// Whether the whole interval of the improvement is beyond what was asked.
fn improvement(
    found: &Comparison,
    decision: &Decision,
    say: &mut impl FnMut(About, Holds, String),
) -> Option<Interval> {
    // A time that counts the failures has its own ratio.
    let speedup = if found.metric == "rmst_ms" {
        found.restricted.as_ref().and_then(|restricted| restricted.speedup)
    } else {
        // A task that the baseline gets right and the candidate never does has no ratio, and would go missing here.
        let lost: Vec<_> = found
            .tasks
            .iter()
            .filter(|task| task.baseline.accepted > 0 && task.candidate.accepted == 0)
            .map(|task| task.key.clone())
            .collect();
        if !lost.is_empty() {
            say(About::Improvement, Holds::Unsure, format!("only the baseline ever gets these right: {}", list(&lost)));
        }
        found.speedup
    };
    let metric = &found.metric;
    let Some(speedup) = speedup else {
        say(
            About::Improvement,
            Holds::Unsure,
            format!("there are not enough accepted runs with `{metric}` for an interval"),
        );
        return None;
    };
    let improvement = found.improvement(speedup);
    let least = decision.min_improvement;
    let holds = if improvement.low > least {
        Holds::Yes
    } else if improvement.high <= least {
        Holds::No
    } else {
        Holds::Unsure
    };
    let (times, better) = (between(&speedup, |times| format!("{times:.2}x")), between(&improvement, percent));
    let asked = if least > 0.0 {
        format!("More than {} was asked", percent(least))
    } else {
        "Any improvement was asked".into()
    };
    let mut why = format!("`{metric}` is {times} as good, which improves it by {better}. {asked}");
    if holds == Holds::Unsure {
        why += &match blocks_needed(found, &speedup, least) {
            Some(blocks) => format!(
                ". If it is really that much better, about {blocks} blocks show it, 4 times of 5. More blocks than \
                 were written down are another experiment"
            ),
            None => ". What was seen is no better than what was asked, so no number of blocks can be said".to_owned(),
        };
    }
    say(About::Improvement, holds, why);
    Some(improvement)
}

/// How many blocks it takes to be sure of an improvement as large as the one that was seen, if there is one: what these
/// blocks say of how much one differs from the next is the pilot.
fn blocks_needed(found: &Comparison, speedup: &Interval, least: f64) -> Option<u64> {
    // The same as `Comparison::improvement`, the other way around.
    let at_least = if found.more_is_better { 1.0 + least } else { 1.0 / (1.0 - least) };
    let pilot = Pilot::from_interval(speedup, found.blocks)?.cautious();
    pilot.blocks_for_power(speedup.estimate, at_least, speedup.confidence, POWER).ok()
}

/// Whether it is still faster with the failures inside, if there are any.
fn failures(found: &Comparison, say: &mut impl FnMut(About, Holds, String)) {
    let nobody_failed = [&found.baseline, &found.candidate].iter().all(|side| side.accepted == side.runs);
    if found.metric != "tvc_ms" || nobody_failed {
        return;
    }
    let speedup = found.restricted.as_ref().and_then(|restricted| Some((restricted, restricted.speedup?)));
    let Some((restricted, speedup)) = speedup else {
        say(About::Failures, Holds::Unsure, "there are too few runs for a restricted mean time".to_owned());
        return;
    };
    let holds = if speedup.low > 1.0 {
        Holds::Yes
    } else if speedup.high < 1.0 {
        Holds::No
    } else {
        Holds::Unsure
    };
    say(
        About::Failures,
        holds,
        format!(
            "with the failures inside it takes {} on average, against {} of the baseline: {} as fast",
            time(restricted.candidate_ms),
            time(restricted.baseline_ms),
            between(&speedup, |times| format!("{times:.2}x"))
        ),
    );
}

/// Whether an accepted task does not cost too much. A command costs nothing, so there nobody asks.
fn cost(found: &Comparison, tasks: bool, decision: &Decision, say: &mut impl FnMut(About, Holds, String)) {
    let costs = |side: &Side| side.cost_per_accepted_usd.clone();
    let sides = [("baseline", costs(&found.baseline)), ("candidate", costs(&found.candidate))];
    if let Some((arm, why)) = sides.iter().find_map(|(arm, cost)| match cost {
        lab_core::Observed::Unknown(why) => Some((arm, why)),
        _ => None,
    }) {
        if tasks {
            say(About::Cost, Holds::Unsure, format!("nobody knows what an accepted task costs with the {arm}: {why}"));
        }
        return;
    }
    let most = decision.max_cost_ratio;
    let Some(ratio) = found.cost_ratio else {
        say(About::Cost, Holds::Unsure, "there are not enough accepted runs to compare what they cost".to_owned());
        return;
    };
    // The whole interval, as with everything else: a cost that nobody is sure of is not one that was allowed.
    let holds = if ratio.high <= most {
        Holds::Yes
    } else if ratio.low > most {
        Holds::No
    } else {
        Holds::Unsure
    };
    let times = between(&ratio, |times| format!("{times:.2}x"));
    say(About::Cost, holds, format!("an accepted task costs {times} as much, and it may cost {most:.2}x"));
}

/// What the answer does not say by itself.
fn notes<'a>(found: &Comparison, runs: impl Iterator<Item = &'a RunRecord>) -> Vec<String> {
    let mut notes = Vec::new();
    match found.dataset {
        Some(Dataset::Simulated) => {
            notes.push("the provider was simulated: this says nothing about the quality of the work".to_owned());
        }
        Some(Dataset::Demo) => notes.push("these numbers are made up, to show what a report looks like".to_owned()),
        Some(Dataset::Real) | None => {}
    }
    let (mut invalid, mut stopped, mut estimated) = (0, 0, 0);
    for run in runs {
        stopped += u32::from(!run.outcome.counts());
        invalid += u32::from(run.outcome.counts() && !run.valid());
        let value = crate::compare::value(run, &found.metric);
        estimated += u32::from(run.valid() && value.value().is_some() && !value.is_known());
    }
    if invalid > 0 {
        notes.push(format!("{invalid} runs cannot be compared, and are left out"));
    }
    if stopped > 0 {
        notes.push(format!("{stopped} runs were stopped by us, and are left out"));
    }
    if estimated > 0 {
        notes.push(format!("`{}` is an estimate in {estimated} runs", found.metric));
    }
    let never: Vec<_> =
        found.tasks.iter().filter(|task| task.baseline.accepted == 0).map(|task| task.key.clone()).collect();
    if !never.is_empty() {
        notes.push(format!("the baseline never gets these right, so they have no ratio: {}", list(&never)));
    }
    if found.tasks.iter().any(|task| task.baseline.runs != task.candidate.runs) {
        notes.push("in some task one arm has more runs than the other".to_owned());
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;
    use lab_core::Observed;
    use lab_core::run::{Cache, example};

    fn metrics() -> Metrics {
        Metrics { primary: "tvc_ms".into(), secondary: Vec::new(), more_is_better: None }
    }

    /// Runs of ten tasks in so many blocks, that take about this long, cost a dollar and are all accepted.
    fn arm(name: &str, blocks: u32, time: f64, seed: u64) -> Vec<RunRecord> {
        let mut rng = Rng::new(seed);
        let mut runs = Vec::new();
        for block in 0..blocks {
            for task in 0..10 {
                let time = time * f64::from(task + 1) * (0.95 + 0.1 * rng.unit());
                runs.push(RunRecord {
                    task: Some(format!("EP-{task:02}").into()),
                    block,
                    cost_usd: Observed::Known(1.0),
                    horizon_ms: 20_000.0,
                    ..example(name, time)
                });
            }
        }
        runs
    }

    fn fail(run: &mut RunRecord, check: &str) {
        run.outcome = Outcome::Rejected { failed: vec![check.to_owned()] };
        run.tvc_ms = None;
    }

    /// Less than this is not worth a change.
    fn some() -> Decision {
        Decision { min_improvement: 0.05, ..Decision::default() }
    }

    fn ask(baseline: &[RunRecord], candidate: &[RunRecord], decision: &Decision) -> Verdict {
        let few = Bootstrap { resamples: 300, ..Bootstrap::default() };
        decide(baseline, candidate, &metrics(), decision, &few).unwrap()
    }

    fn holds(verdict: &Verdict, about: About) -> Vec<Holds> {
        verdict.reasons.iter().filter(|reason| reason.about == about).map(|reason| reason.holds).collect()
    }

    #[test]
    fn what_is_faster_and_as_good_is_adopted() {
        let verdict = ask(&arm("A", 10, 1000.0, 1), &arm("C", 10, 700.0, 2), &Decision::default());
        assert_eq!(verdict.answer, Answer::Adopt, "{:#?}", verdict.reasons);
        assert!((verdict.improvement.unwrap().estimate - 0.3).abs() < 0.03);
        assert!(verdict.reasons.iter().all(|reason| reason.holds == Holds::Yes));
    }

    #[test]
    fn a_faster_arm_that_fails_more_is_never_adopted() {
        let baseline = arm("A", 10, 1000.0, 1);
        for failures in 1..=100 {
            let mut candidate = arm("C", 10, 10.0, 2);
            for run in candidate.iter_mut().take(failures) {
                fail(run, "tests");
            }
            let verdict = ask(&baseline, &candidate, &Decision::default());
            assert_ne!(verdict.answer, Answer::Adopt, "{failures} failures: {:#?}", verdict.reasons);
            if failures > 20 {
                assert_eq!(verdict.answer, Answer::Reject, "{failures}");
            }
        }
    }

    #[test]
    fn the_same_is_no_improvement() {
        let (one, same) = (arm("A", 10, 1000.0, 1), arm("C", 10, 1000.0, 2));
        let verdict = ask(&one, &same, &some());
        assert_eq!(verdict.answer, Answer::Reject);
        assert_eq!(holds(&verdict, About::Improvement), [Holds::No]);
        assert_eq!(holds(&verdict, About::Quality), [Holds::Yes]);
        // Who does not say how much is worth it cannot be told that this is nothing.
        assert_eq!(ask(&one, &same, &Decision::default()).answer, Answer::NotEnough);
    }

    #[test]
    fn a_small_improvement_that_is_sure_is_one_unless_more_was_asked() {
        let (one, better) = (arm("A", 10, 1000.0, 1), arm("C", 10, 970.0, 2));
        assert_eq!(ask(&one, &better, &some()).answer, Answer::Reject);
        let verdict = ask(&one, &better, &Decision::default());
        assert_eq!(verdict.answer, Answer::Adopt);
        let reason = verdict.reasons.iter().find(|reason| reason.about == About::Improvement).unwrap();
        assert!(reason.why.ends_with("Any improvement was asked"), "{}", reason.why);
    }

    #[test]
    fn few_runs_cannot_tell_and_the_answer_says_how_many_can() {
        let verdict = ask(&arm("A", 2, 1000.0, 1), &arm("C", 2, 500.0, 2), &Decision::default());
        assert_eq!(verdict.answer, Answer::NotEnough);
        assert_eq!(holds(&verdict, About::Data), [Holds::Unsure]);
        let quality = verdict.reasons.iter().find(|reason| reason.about == About::Quality).unwrap();
        assert!(quality.why.contains("about 73 runs"), "{}", quality.why);
        assert_eq!(ask(&[], &[], &Decision::default()).answer, Answer::NotEnough);
    }

    #[test]
    fn a_result_that_is_not_sure_says_how_many_blocks_would_be() {
        // Blocks that differ a lot: one arm is a tenth faster, and six of them cannot show it.
        let noisy = |name: &str, time: f64, seed: u64, blocks: u32| {
            let mut rng = Rng::new(seed);
            (0..blocks)
                .map(|block| RunRecord { block, ..example(name, time * (0.6 + 0.8 * rng.unit())) })
                .collect::<Vec<_>>()
        };
        let why = |seed: u64, blocks: u32| {
            let verdict = ask(&noisy("A", 1000.0, seed, blocks), &noisy("C", 800.0, seed + 100, blocks), &some());
            let reason = verdict.reasons.into_iter().find(|reason| reason.about == About::Improvement).unwrap();
            (reason.holds, reason.why)
        };
        let unsure: Vec<String> = (1..=20)
            .map(|seed| why(seed, 8))
            .filter(|(holds, _)| *holds == Holds::Unsure)
            .map(|(_, why)| why)
            .collect();
        assert!(unsure.len() > 5, "only {}", unsure.len());
        for why in &unsure {
            let said = why.split("about ").nth(1).and_then(|rest| rest.split(' ').next()?.parse::<u64>().ok());
            // Either it asks for more blocks than there were, or it says why it cannot.
            assert!(said.map_or(why.contains("no number of blocks"), |blocks| blocks > 8), "{why}");
        }
        assert!(unsure.iter().any(|why| why.contains("blocks show it")), "{unsure:?}");
        // Who is sure is not told to go on.
        let verdict = ask(&arm("A", 10, 1000.0, 1), &arm("C", 10, 700.0, 2), &Decision::default());
        assert!(verdict.reasons.iter().all(|reason| !reason.why.contains("blocks show it")));
    }

    #[test]
    fn one_critical_failure_is_enough() {
        let baseline = arm("A", 10, 1000.0, 1);
        let mut candidate = arm("C", 10, 500.0, 2);
        fail(&mut candidate[3], "no secrets");
        let lenient = Decision { quality_margin: 0.5, max_cost_ratio: 9.0, ..Decision::default() };
        assert_eq!(ask(&baseline, &candidate, &lenient).answer, Answer::Adopt);
        let strict = Decision { critical_checks: vec!["no secrets".into()], ..lenient };
        let verdict = ask(&baseline, &candidate, &strict);
        assert_eq!(verdict.answer, Answer::Reject);
        assert_eq!(holds(&verdict, About::CriticalChecks), [Holds::No]);

        // If the baseline fails it in the same task, the candidate did not break it.
        let mut worse = baseline.clone();
        fail(&mut worse[13], "no secrets");
        assert_eq!(holds(&ask(&worse, &candidate, &strict), About::CriticalChecks), [Holds::Yes]);
        // In another task it does not excuse anything.
        let mut elsewhere = baseline;
        fail(&mut elsewhere[14], "no secrets");
        assert_eq!(holds(&ask(&elsewhere, &candidate, &strict), About::CriticalChecks), [Holds::No]);
    }

    #[test]
    fn what_a_task_calls_critical_is_critical_though_the_experiment_forgets_it() {
        let lenient = Decision { quality_margin: 0.5, max_cost_ratio: 9.0, ..Decision::default() };
        let mark = |runs: &mut Vec<RunRecord>| {
            for run in runs.iter_mut().filter(|run| run.task == Some("EP-03".into())) {
                run.critical = vec!["integrity".into()];
            }
        };
        let (mut baseline, mut candidate) = (arm("A", 10, 1000.0, 1), arm("C", 10, 500.0, 2));
        mark(&mut baseline);
        mark(&mut candidate);
        let verdict = ask(&baseline, &candidate, &lenient);
        assert_eq!((verdict.answer, holds(&verdict, About::CriticalChecks)), (Answer::Adopt, vec![Holds::Yes]));
        // In a task that does not say that it is critical, a check with the same name is one like the others.
        fail(&mut candidate[4], "integrity");
        assert_eq!(ask(&baseline, &candidate, &lenient).answer, Answer::Adopt);
        fail(&mut candidate[3], "integrity");
        let verdict = ask(&baseline, &candidate, &lenient);
        assert_eq!((verdict.answer, holds(&verdict, About::CriticalChecks)), (Answer::Reject, vec![Holds::No]));
        assert!(verdict.reasons.iter().any(|reason| reason.why.contains("`integrity` fails in 1 runs")));
    }

    #[test]
    fn what_costs_too_much_or_nobody_knows_is_not_adopted() {
        let baseline = arm("A", 10, 1000.0, 1);
        let mut candidate = arm("C", 10, 500.0, 2);
        for run in &mut candidate {
            run.cost_usd = Observed::Known(1.5);
        }
        let verdict = ask(&baseline, &candidate, &Decision::default());
        assert_eq!((verdict.answer, holds(&verdict, About::Cost)), (Answer::Reject, vec![Holds::No]));
        candidate[7].cost_usd = Observed::unknown("the stream was cut");
        let verdict = ask(&baseline, &candidate, &Decision::default());
        assert_eq!((verdict.answer, holds(&verdict, About::Cost)), (Answer::NotEnough, vec![Holds::Unsure]));
    }

    #[test]
    fn a_cost_that_only_looks_fine_is_not_enough() {
        let baseline = arm("A", 10, 1000.0, 1);
        let mut candidate = arm("C", 10, 500.0, 2);
        // Nearly always cheaper, and now and then a run that costs as much as many.
        for run in &mut candidate {
            run.cost_usd = Observed::Known(if run.block == 4 { 3.5 } else { 0.8 });
        }
        let verdict = ask(&baseline, &candidate, &Decision::default());
        let ratio = verdict.comparison.cost_ratio.unwrap();
        assert!(ratio.estimate < 1.1 && ratio.high > 1.1, "{ratio:?}");
        assert_eq!((verdict.answer, holds(&verdict, About::Cost)), (Answer::NotEnough, vec![Holds::Unsure]));
    }

    #[test]
    fn a_command_is_not_asked_what_it_costs() {
        let strip = |runs: Vec<RunRecord>| -> Vec<_> {
            let mut block = 0;
            let mut next = || {
                block += 1;
                block
            };
            runs.into_iter()
                .filter(|run| run.task == Some("EP-00".into()))
                .map(|run| RunRecord { task: None, block: next(), cost_usd: Observed::unknown("a command"), ..run })
                .collect()
        };
        let verdict = ask(&strip(arm("A", 80, 1000.0, 1)), &strip(arm("C", 80, 500.0, 2)), &Decision::default());
        assert_eq!((verdict.answer, holds(&verdict, About::Cost)), (Answer::Adopt, vec![]));
    }

    #[test]
    fn a_task_that_only_one_arm_did_is_not_forgotten() {
        let baseline = arm("A", 10, 1000.0, 1);
        let mut candidate = arm("C", 10, 500.0, 2);
        candidate.retain(|run| run.task != Some("EP-09".into()));
        let verdict = ask(&baseline, &candidate, &Decision::default());
        assert_eq!(verdict.answer, Answer::NotEnough);
        assert!(verdict.reasons.iter().any(|reason| reason.why.contains("EP-09")));
        // Nor is one that the candidate never gets right, even where quality may be a disaster.
        let mut candidate = arm("C", 10, 500.0, 2);
        for run in candidate.iter_mut().filter(|run| run.task == Some("EP-09".into())) {
            fail(run, "tests");
        }
        let blind = Decision { quality_margin: 0.9, ..Decision::default() };
        assert_ne!(ask(&baseline, &candidate, &blind).answer, Answer::Adopt);
    }

    #[test]
    fn cold_and_warm_are_two_things() {
        let mut baseline = arm("A", 10, 1000.0, 1);
        let mut candidate = arm("C", 10, 500.0, 2);
        for run in &mut baseline {
            run.cache = Cache::Cold;
        }
        assert_eq!(ask(&baseline, &candidate, &Decision::default()).answer, Answer::NotEnough);
        for run in &mut candidate {
            run.cache = Cache::Cold;
        }
        assert_eq!(ask(&baseline, &candidate, &Decision::default()).answer, Answer::Adopt);
    }

    #[test]
    fn what_is_left_out_is_said() {
        let mut candidate = arm("C", 10, 500.0, 2);
        candidate[0].problems.push("fast mode".into());
        candidate[1].outcome = Outcome::Stopped { why: "Ctrl-C".into() };
        let verdict = ask(&arm("A", 10, 1000.0, 1), &candidate, &Decision::default());
        assert!(verdict.notes.iter().any(|note| note.starts_with("1 runs cannot")), "{:?}", verdict.notes);
        assert!(verdict.notes.iter().any(|note| note.starts_with("1 runs were stopped")), "{:?}", verdict.notes);
        let text = serde_json::to_string(&verdict).unwrap();
        assert_eq!(serde_json::from_str::<Verdict>(&text).unwrap(), verdict);
    }
}
