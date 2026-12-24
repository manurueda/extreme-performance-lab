//! Two runs next to each other, or two arms.

use crate::doc::{Doc, Table};
use crate::experiment::{
    Judged, answer, candidates, comparison_table, judged, leave_out_strangers, reason, split, verdicts,
};
use crate::run::{self, RunReport};
use crate::say;
use anyhow::{Result, bail};
use lab_core::environment::Difference;
use lab_core::experiment::Metrics;
use lab_core::run::{Dataset, RunRecord};
use lab_core::task::Split;
use lab_core::{ExperimentId, Observed};
use lab_stats::{Bootstrap, Verdict};
use lab_store::{Store, Which};
use serde::Serialize;
use std::collections::BTreeSet;

/// What two things have to say next to each other.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "of", rename_all = "snake_case")]
#[expect(clippy::large_enum_variant, reason = "there is one for each answer")]
pub enum Comparison {
    /// Two runs. One against one proves nothing, and the answer says so.
    Runs {
        /// The first one.
        one: RunReport,
        /// The other one.
        other: RunReport,
        /// What is not the same where they ran.
        differences: Vec<Difference>,
        /// Metric by metric.
        metrics: Vec<Pair>,
    },
    /// Two arms, of the same experiment or of two.
    Arms {
        /// The first one, which takes the place of the baseline.
        one: String,
        /// The other one.
        other: String,
        /// Where the numbers come from.
        dataset: Dataset,
        /// What is not the same where they ran.
        differences: Vec<Difference>,
        /// What has to be known about what they are judged by.
        notes: Vec<String>,
        /// What the runs say, for the tasks to develop with and for those that are kept apart.
        verdicts: Vec<(Option<Split>, Verdict)>,
    },
}

/// A metric in two runs.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pair {
    /// Its name.
    pub metric: String,
    /// In the first one.
    pub one: Observed<f64>,
    /// In the other one.
    pub other: Observed<f64>,
    /// The other one, for each one of the first.
    pub ratio: Option<f64>,
}

/// Compares two runs, or two arms written as `EXP-0001/arm`.
pub fn compare(
    store: &Store,
    one: &str,
    other: &str,
    dataset: Dataset,
    metric: Option<&str>,
    bootstrap: &Bootstrap,
) -> Result<Comparison> {
    match (arm(store, one)?, arm(store, other)?) {
        (Some(one), Some(other)) => arms(store, &one, &other, dataset, metric, bootstrap),
        (None, None) => runs(store, one, other),
        _ => bail!("one of them is a run and the other one is an arm: compare two runs, or two arms"),
    }
}

/// Whether somebody means an arm: `EXPERIMENT/ARM`, and no run has a line in its name.
fn arm(store: &Store, said: &str) -> Result<Option<(ExperimentId, String)>> {
    let Some((id, arm)) = said.split_once('/') else { return Ok(None) };
    if store.run(&said.into()).is_ok() {
        return Ok(None);
    }
    Ok(Some((id.into(), arm.to_owned())))
}

fn runs(store: &Store, one: &str, other: &str) -> Result<Comparison> {
    let ids = (run::find(store, one)?, run::find(store, other)?);
    let records = (store.run(&ids.0)?, store.run(&ids.1)?);
    if records.0.dataset != records.1.dataset {
        bail!(lab_stats::Error::MixedDatasets(records.0.dataset, records.1.dataset));
    }
    let one = run::report(store, &ids.0, run::PIECES)?;
    let other = run::report(store, &ids.1, run::PIECES)?;
    let names: BTreeSet<&String> = one.metrics.keys().chain(other.metrics.keys()).collect();
    let metrics = names
        .into_iter()
        .filter_map(|name| {
            let of =
                |run: &RunReport| run.metrics.get(name).cloned().unwrap_or_else(|| Observed::unknown("nobody says it"));
            let (first, second) = (of(&one), of(&other));
            let ratio = match (first.value(), second.value()) {
                (None, None) => return None,
                (Some(first), Some(second)) if *first > 0.0 => Some(second / first),
                _ => None,
            };
            Some(Pair { metric: name.clone(), one: first, other: second, ratio })
        })
        .collect();
    let differences = records.0.environment.differences(&records.1.environment, &[]);
    Ok(Comparison::Runs { one, other, differences, metrics })
}

fn arms(
    store: &Store,
    one: &(ExperimentId, String),
    other: &(ExperimentId, String),
    dataset: Dataset,
    metric: Option<&str>,
    bootstrap: &Bootstrap,
) -> Result<Comparison> {
    let of = |(id, arm): &(ExperimentId, String)| -> Result<Vec<RunRecord>> {
        let runs = store.runs(&Which::of(dataset).experiment(id.clone()).arm(arm.clone()))?;
        if runs.is_empty() {
            bail!("there are no {dataset} runs of `{id}/{arm}`");
        }
        Ok(runs)
    };
    if one == other {
        bail!("those are the same arm");
    }
    let (mut first, mut second) = (of(one)?, of(other)?);
    // What was written before measuring decides. With two experiments, what the first one says.
    let mut all = store.runs(&Which::of(dataset).experiment(one.0.clone()))?;
    let Judged { experiment, notes, .. } = judged(store, &one.0, &all)?;
    if one.0 == other.0 {
        // The same runs count as in the answer of the experiment, which looks at all of its arms.
        leave_out_strangers(experiment.as_ref(), &mut all, &mut Vec::new());
        first = all.iter().filter(|run| run.arm == one.1).cloned().collect();
        second = all.into_iter().filter(|run| run.arm == other.1).collect();
    }
    let candidates = experiment.as_ref().map_or(1, candidates);
    let decision = experiment.as_ref().map(|one| one.decision.clone()).unwrap_or_default();
    let mut metrics = experiment.map(|one| one.metrics).unwrap_or_else(|| Metrics {
        primary: if first.iter().any(|run| run.tvc_ms.is_some()) { "tvc_ms" } else { "wall_ms" }.to_owned(),
        secondary: Vec::new(),
        more_is_better: None,
    });
    if let Some(metric) = metric.filter(|metric| *metric != metrics.primary) {
        metrics = Metrics { primary: metric.to_owned(), secondary: Vec::new(), more_is_better: None };
    }
    let (baseline, candidate): (Vec<_>, Vec<_>) = (first.iter().collect(), second.iter().collect());
    let mut found = Vec::new();
    for (split, verdict) in verdicts(&baseline, &candidate, &metrics, &decision, candidates, bootstrap) {
        found.push((split, verdict?));
    }
    let mut differences: Vec<Difference> = Vec::new();
    for run in &second {
        for found in first[first.len() - 1].environment.differences(&run.environment, &["claude.configuration"]) {
            if !differences.contains(&found) {
                differences.push(found);
            }
        }
    }
    let name = |(id, arm): &(ExperimentId, String)| format!("{id}/{arm}");
    Ok(Comparison::Arms { one: name(one), other: name(other), dataset, differences, notes, verdicts: found })
}

impl Comparison {
    /// For people.
    pub fn doc(&self) -> Doc {
        let mut doc = Doc::new();
        match self {
            Self::Runs { one, other, differences, metrics } => {
                let dataset = one.dataset.unwrap_or_default();
                doc.title(say::heading(dataset, &format!("{} and {}", one.run_id, other.run_id)));
                warn(&mut doc, dataset);
                doc.text(
                    "It is one run against one: it shows where the time went, and it does not prove that anything is \
                     faster. For that there are experiments.",
                );
                let mut ended = Table::new(&["run", "arm", "task", "outcome"]);
                for run in [one, other] {
                    ended.row(vec![
                        run.run_id.to_string(),
                        run.arm.clone().unwrap_or_default(),
                        run.task.clone().unwrap_or_default(),
                        run.ended.as_ref().map_or("", |run| run.outcome).to_owned(),
                    ]);
                }
                doc.table(&say::heading(dataset, "How they ended"), ended);
                different(&mut doc, differences, dataset);
                let mut table = Table::new(&["metric", ">first", ">second", ">second/first"]);
                for pair in metrics {
                    table.row(vec![
                        pair.metric.clone(),
                        say::observed(&pair.metric, &pair.one),
                        say::observed(&pair.metric, &pair.other),
                        pair.ratio.map(say::times).unwrap_or_default(),
                    ]);
                }
                doc.table(&say::heading(dataset, "Metrics"), table);
            }
            Self::Arms { one, other, dataset, differences, notes, verdicts } => {
                doc.title(say::heading(*dataset, &format!("{other} against {one}")));
                warn(&mut doc, *dataset);
                doc.list(notes.clone());
                for (tasks, verdict) in verdicts {
                    let name = format!("{}{}", answer(verdict.answer), split(*tasks));
                    doc.section(say::heading(*dataset, &name));
                    doc.list(verdict.reasons.iter().map(reason).collect());
                    doc.list(verdict.notes.clone());
                    let name = format!("Task by task, by {}{}", verdict.comparison.metric, split(*tasks));
                    doc.table(&say::heading(*dataset, &name), comparison_table(&verdict.comparison));
                }
                different(&mut doc, differences, *dataset);
            }
        }
        doc
    }
}

fn warn(doc: &mut Doc, dataset: Dataset) {
    if let Some(warning) = say::warning(dataset) {
        doc.warning(warning);
    }
}

fn different(doc: &mut Doc, differences: &[Difference], dataset: Dataset) {
    let mut table = Table::new(&["what", "first", "second"]);
    for one in differences {
        table.row(vec![one.what.clone(), one.one.clone(), one.other.clone()]);
    }
    doc.table(&say::heading(dataset, "What was not the same where they ran, and may be the reason"), table);
}
