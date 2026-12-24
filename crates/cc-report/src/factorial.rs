//! What each factor of an experiment does, and what two of them do together that each alone does not.

use crate::doc::{Doc, Table};
use crate::experiment::{ExperimentReport, judged, reports};
use crate::say;
use anyhow::{Context, Result, bail};
use lab_core::ExperimentId;
use lab_core::experiment::Role;
use lab_core::run::Dataset;
use lab_core::task::Split;
use lab_stats::effects::{Effect, Observation, effects};
use lab_stats::{Bootstrap, design};
use lab_store::{Store, Which};
use serde::Serialize;
use std::collections::BTreeSet;

/// What a factorial says.
#[derive(Debug, Clone, Serialize)]
pub struct Factorial {
    /// The experiment.
    pub id: ExperimentId,
    /// Where the numbers come from.
    pub dataset: Dataset,
    /// The metric.
    pub metric: String,
    /// The factors and their levels. The first one of each is the usual one.
    pub factors: Vec<(String, Vec<String>)>,
    /// What each level does, and what they do together.
    pub effects: Vec<Named>,
    /// Why there are no effects, if there are none.
    pub why_not: Option<String>,
    /// What else has to be known.
    pub notes: Vec<String>,
    /// Every combination, with its failures.
    pub report: ExperimentReport,
}

/// An effect with its names.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Named {
    /// Such as `shell = zsh -f`, or two of them with `and` in between.
    pub name: String,
    /// Whether it is what two or more do together, and not what one does.
    pub interaction: bool,
    /// The numbers.
    pub effect: Effect,
    /// Whether it surely is better, or surely worse. Nothing if these runs cannot tell. Of what several do together it
    /// says whether together they do more than each one promises.
    pub better: Option<bool>,
}

/// Works it out, with the interactions of up to `together` factors.
pub fn factorial(
    store: &Store,
    id: &ExperimentId,
    dataset: Dataset,
    metric: Option<&str>,
    together: usize,
    bootstrap: &Bootstrap,
) -> Result<Factorial> {
    let runs = store.runs(&Which::of(dataset).experiment(id.clone()))?;
    let definition =
        judged(store, id, &runs)?.experiment.with_context(|| format!("`{id}` is not in the folder of experiments"))?;
    if definition.factors.is_empty() {
        bail!("`{id}` has no factors: `cc-report experiment {id}` compares its arms");
    }
    let report =
        reports(store, id, &[dataset], metric, bootstrap)?.pop().context("an experiment that is there has a report")?;
    let arms = design::arms(&definition)?;
    // Whoever looks for the best combination develops. What was kept apart is to confirm it, so it is not in here.
    let develops = report.results.iter().any(|run| run.split != Some(Split::Reserved));
    let looked_at = |split: Option<Split>| !develops || split != Some(Split::Reserved);
    let accepted = report.results.iter().filter(|run| run.valid && run.outcome == "accepted" && looked_at(run.split));
    let observations: Vec<Observation> = accepted
        .filter_map(|run| {
            let levels = arms.iter().find(|one| one.arm.name == run.arm)?.levels.clone();
            Some(Observation {
                levels,
                task: run.task.clone(),
                block: run.block,
                value: *run.values.get(&report.metric)?,
            })
        })
        .collect();
    let levels: Vec<usize> = definition.factors.iter().map(|factor| factor.levels.len()).collect();
    let (seen, observations) = only_what_was_seen(&levels, observations);
    let levels: Vec<usize> = seen.iter().map(|(_, levels)| levels.len()).collect();
    let more = report.more_is_better;
    let bootstrap = bootstrap.with_confidence(definition.decision.confidence);
    let (found, why_not) = match effects(&levels, &observations, together, &bootstrap) {
        Ok(found) => (found, None),
        Err(problem) => (Vec::new(), Some(problem.to_string())),
    };
    let named = found
        .into_iter()
        .map(|effect| {
            let names: Vec<String> = effect
                .of
                .iter()
                .map(|&(factor, level)| {
                    let (factor, levels) = &seen[factor];
                    let factor = &definition.factors[*factor];
                    format!("{} = {}", factor.name, factor.levels[levels[level]].name)
                })
                .collect();
            let up = match (effect.ratio.low > 1.0, effect.ratio.high < 1.0) {
                (true, _) => Some(true),
                (_, true) => Some(false),
                _ => None,
            };
            Named {
                name: names.join(" and "),
                interaction: effect.of.len() > 1,
                better: up.zip(more).map(|(up, more)| up == more),
                effect,
            }
        })
        .collect::<Vec<_>>();

    let mut notes = Vec::new();
    let is_seen = |at: usize, level: usize| seen.iter().any(|(of, levels)| *of == at && levels.contains(&level));
    let unseen: Vec<String> = definition
        .factors
        .iter()
        .enumerate()
        .flat_map(|(at, factor)| factor.levels.iter().enumerate().map(move |(level, one)| (at, level, factor, one)))
        .filter(|(at, level, ..)| *level > 0 && !is_seen(*at, *level))
        .map(|(.., factor, one)| format!("{} = {}", factor.name, one.name))
        .collect();
    if !unseen.is_empty() {
        notes.push(format!("without one accepted run, and so in no effect: {}", unseen.join(", ")));
    }
    let failed: usize = report.arms.iter().map(|arm| arm.side.runs - arm.side.accepted).sum();
    if failed > 0 {
        notes.push(format!("not accepted, and so in no effect: {}. They are below", say::many(failed, "run")));
    }
    if named.iter().any(|one| one.interaction && one.better.is_some()) {
        notes.push(
            "some factors touch each other, so what each one does alone cannot be multiplied: only a combination that \
             was measured counts"
                .to_owned(),
        );
    }
    if named.len() > 1 {
        notes.push(format!(
            "of {} effects some can look sure by luck: whoever picks one has to confirm it",
            named.len()
        ));
    }
    if report.results.iter().any(|run| !looked_at(run.split)) {
        notes.push("the runs of tasks that were kept apart are in no effect".to_owned());
    }
    if let Some(best) = best(&report) {
        notes.push(format!(
            "the best combination that was measured is `{best}`. Confirm it in tasks that were kept apart before \
             believing it"
        ));
    }
    Ok(Factorial {
        id: id.clone(),
        dataset,
        metric: report.metric.clone(),
        factors: definition
            .factors
            .iter()
            .map(|factor| (factor.name.clone(), factor.levels.iter().map(|level| level.name.clone()).collect()))
            .collect(),
        effects: named,
        why_not,
        notes,
        report,
    })
}

/// The factors that can say something, each with the levels that have some measurement, and the measurements with the
/// places in those lists. A level can be missing whole: it only runs if somebody asks, or what it needs is not here. If the
/// first level of a factor is missing there is nothing to compare with, and all stays as it is.
fn only_what_was_seen(
    levels: &[usize],
    mut observations: Vec<Observation>,
) -> (Vec<(usize, Vec<usize>)>, Vec<Observation>) {
    let there = |factor: usize| {
        let seen: BTreeSet<usize> = observations.iter().map(|one| one.levels[factor]).collect();
        (factor, seen.into_iter().collect::<Vec<_>>())
    };
    let seen: Vec<_> = (0..levels.len()).map(there).collect();
    let compares = seen.iter().any(|(_, levels)| levels.len() > 1);
    if !compares || seen.iter().any(|(_, levels)| levels.first() != Some(&0)) {
        return (levels.iter().map(|all| (0..*all).collect()).enumerate().collect(), observations);
    }
    let seen: Vec<_> = seen.into_iter().filter(|(_, levels)| levels.len() > 1).collect();
    for one in &mut observations {
        let place = |(factor, levels): &(usize, Vec<usize>)| levels.binary_search(&one.levels[*factor]).unwrap_or(0);
        one.levels = seen.iter().map(place).collect();
    }
    (seen, observations)
}

/// The combination that is the most times better than the baseline, if one is better, in the tasks to develop with if
/// there are any: whoever chooses with those that were kept apart has nothing left to confirm it.
fn best(report: &ExperimentReport) -> Option<String> {
    let speedups = report.arms.iter().filter_map(|arm| {
        let of_arm = report.against.iter().filter(|one| one.arm == arm.name);
        let speedup = of_arm.min_by_key(|one| one.split)?.verdict.as_ref()?.comparison.speedup?;
        (speedup.estimate > 1.0).then_some((speedup.estimate, &arm.name))
    });
    speedups.max_by(|one, other| one.0.total_cmp(&other.0)).map(|(_, arm)| arm.clone())
}

impl Factorial {
    /// For people.
    pub fn doc(&self) -> Doc {
        let mut doc = Doc::new();
        doc.title(say::heading(self.dataset, &format!("{}: what each factor does to {}", self.id, self.metric)));
        if let Some(warning) = say::warning(self.dataset) {
            doc.warning(warning);
        }
        let factors = self.factors.iter().map(|(name, levels)| format!("{name}: {}", levels.join(", ")));
        doc.list(factors.collect());
        if let Some(why) = &self.why_not {
            doc.text(format!("There are no effects: {why}"));
        }
        for (interaction, name) in [(false, "Each one alone"), (true, "What they do together beyond that")] {
            let mut table = Table::new(&["factor", "times the metric", "what it means"]);
            for one in self.effects.iter().filter(|one| one.interaction == interaction) {
                let means = match (one.better, interaction) {
                    (Some(true), false) => "better",
                    (Some(false), false) => "worse",
                    (Some(true), true) => "together, better than each one promises",
                    (Some(false), true) => "together, worse than each one promises",
                    (None, _) => "these runs cannot tell",
                };
                table.row(vec![
                    one.name.clone(),
                    say::interval(Some(&one.effect.ratio), |value| format!("{value:.3}x")),
                    means.to_owned(),
                ]);
            }
            doc.table(&say::heading(self.dataset, name), table);
        }
        doc.list(self.notes.clone());
        let mut table = Table::new(&["combination", ">accepted", ">median", "times better"]);
        for arm in &self.report.arms {
            let speedup = self.report.verdict_of(&arm.name).and_then(|verdict| verdict.comparison.speedup);
            table.row(vec![
                arm.name.clone(),
                format!("{} of {}", arm.side.accepted, arm.side.runs),
                arm.side
                    .summary
                    .as_ref()
                    .map_or_else(|| say::UNKNOWN.to_owned(), |one| say::number(&self.metric, one.median)),
                match arm.role {
                    Some(Role::Baseline) => "the baseline".to_owned(),
                    _ => say::interval(speedup.as_ref(), say::times),
                },
            ]);
        }
        doc.table(&say::heading(self.dataset, "Every combination"), table);
        doc
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_that_nobody_ran_takes_nothing_from_the_others() {
        let one = |levels: &[usize]| Observation { levels: levels.into(), task: String::new(), block: 1, value: 1.0 };
        // Two of the three levels of the first factor, one of the second, and all of the third.
        let some = vec![one(&[0, 0, 0]), one(&[2, 0, 1]), one(&[0, 0, 1])];
        let (seen, moved) = only_what_was_seen(&[3, 2, 2], some);
        assert_eq!(seen, [(0, vec![0, 2]), (2, vec![0, 1])]);
        assert_eq!(moved.iter().map(|one| one.levels.clone()).collect::<Vec<_>>(), [[0, 0], [1, 1], [0, 1]]);
        // Without the usual one there is nothing to compare the others with.
        let (seen, moved) = only_what_was_seen(&[2, 2], vec![one(&[1, 0]), one(&[1, 1])]);
        assert_eq!(seen, [(0, vec![0, 1]), (1, vec![0, 1])]);
        assert_eq!(moved[1].levels, [1, 1]);
    }
}
