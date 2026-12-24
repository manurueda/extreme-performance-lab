//! Every arm of every experiment, always with how many runs there were and how many were accepted.

use crate::doc::{Doc, Table};
use crate::experiment::{ExperimentReport, of_runs, role};
use crate::say;
use anyhow::Result;
use lab_core::experiment::Role;
use lab_core::run::{Dataset, RunRecord};
use lab_core::{ExperimentId, Observed};
use lab_stats::{Answer, Bootstrap, Interval};
use lab_store::{Store, Which};
use serde::Serialize;
use std::collections::BTreeMap;

/// The rows of one dataset. Another one has a scoreboard of its own.
#[derive(Debug, Clone, Serialize)]
pub struct Scoreboard {
    /// Where all of these numbers come from.
    pub dataset: Dataset,
    /// What whoever reads the numbers has to know, if they are not real.
    pub warning: Option<&'static str>,
    /// Each arm of each experiment.
    pub rows: Vec<Row>,
    /// Runs that are of no experiment, and so are not here.
    pub alone: usize,
}

/// One arm.
#[derive(Debug, Clone, Serialize)]
pub struct Row {
    /// Of which experiment.
    pub experiment: ExperimentId,
    /// What that one is about.
    pub title: Option<String>,
    /// The arm.
    pub arm: String,
    /// What it is for.
    pub role: Option<Role>,
    /// How many runs were accepted.
    pub accepted: usize,
    /// How many count.
    pub runs: usize,
    /// In how many blocks.
    pub repetitions: usize,
    /// The accepted ones, of those that count.
    pub success: Option<Interval>,
    /// What decides in this experiment.
    pub metric: String,
    /// Its median in accepted runs.
    pub median: Option<f64>,
    /// The median, with its interval.
    pub interval: Option<Interval>,
    /// How many times better than the baseline. Over 1 it is better. If some tasks are kept apart, in those.
    pub speedup: Option<Interval>,
    /// The mean time with the failures inside.
    pub rmst_ms: Observed<f64>,
    /// The most agents at once, as a median of the accepted runs.
    pub agents_peak: Option<f64>,
    /// Tokens written each second by all the agents, as a median of the accepted runs.
    pub tps_task: Option<f64>,
    /// Tokens written each second by an agent while it writes, as a median of the accepted runs.
    pub tps_active: Option<f64>,
    /// How much came from the cache, as a median of the accepted runs.
    pub cache_share: Option<f64>,
    /// How busy the processors were, from 0 to 1, as a median of the accepted runs. Nothing if nobody measured it.
    pub cpu_ratio: Option<f64>,
    /// The most memory that the machine had in use, as a median of the accepted runs. Nothing if nobody measured it.
    pub memory_used_bytes: Option<f64>,
    /// Requests that failed for good, in all the runs that count and say it.
    pub requests_failed: Option<f64>,
    /// All the tokens for each accepted run.
    pub tokens_per_accepted: Observed<f64>,
    /// What each accepted run cost, failures too.
    pub cost_per_accepted_usd: Observed<f64>,
    /// What to do with it, in every group of tasks. Nothing for the baseline.
    pub answer: Option<Answer>,
}

/// The report of every experiment with runs of this dataset, and how many runs are of none.
pub fn experiments(store: &Store, dataset: Dataset, bootstrap: &Bootstrap) -> Result<(Vec<ExperimentReport>, usize)> {
    let (groups, alone) = by_experiment(store.runs(&Which::of(dataset))?);
    let mut all = Vec::new();
    for (id, runs) in groups {
        all.push(of_runs(store, &id, dataset, runs, None, bootstrap)?);
    }
    Ok((all, alone))
}

/// These runs by their experiment, and how many are of none.
pub fn by_experiment(runs: Vec<RunRecord>) -> (BTreeMap<ExperimentId, Vec<RunRecord>>, usize) {
    let (mut groups, mut alone) = (BTreeMap::<_, Vec<_>>::new(), 0);
    for run in runs {
        match &run.experiment {
            Some(id) => groups.entry(id.clone()).or_default().push(run),
            None => alone += 1,
        }
    }
    (groups, alone)
}

/// The scoreboard of some reports, which are all of this dataset.
pub fn scoreboard(dataset: Dataset, reports: &[ExperimentReport], alone: usize) -> Scoreboard {
    let rows = reports.iter().filter(|one| one.dataset == dataset).flat_map(rows).collect();
    Scoreboard { dataset, warning: say::warning(dataset), rows, alone }
}

fn rows(report: &ExperimentReport) -> impl Iterator<Item = Row> {
    report.arms.iter().map(|arm| {
        let verdict = report.verdict_of(&arm.name);
        let median = |metric: &str| arm.medians.get(metric).map(|(value, _)| *value);
        let failed: Vec<f64> = report
            .results
            .iter()
            .filter(|run| run.arm == arm.name && run.valid)
            .filter_map(|run| run.values.get("requests_failed").copied())
            .collect();
        Row {
            experiment: report.id.clone(),
            title: report.title.clone(),
            arm: arm.name.clone(),
            role: arm.role,
            accepted: arm.side.accepted,
            runs: arm.side.runs,
            repetitions: arm.repetitions,
            success: arm.side.success,
            metric: report.metric.clone(),
            median: arm.side.summary.as_ref().map(|summary| summary.median),
            interval: arm.side.median,
            speedup: verdict.and_then(|verdict| {
                let found = &verdict.comparison;
                let restricted = found.restricted.as_ref().and_then(|one| one.speedup);
                if found.metric == "rmst_ms" { restricted } else { found.speedup }
            }),
            rmst_ms: arm.rmst_ms.clone(),
            agents_peak: median("agents_peak"),
            tps_task: median("tps_task"),
            tps_active: median("tps_active"),
            cache_share: median("cache_share"),
            cpu_ratio: median("cpu_ratio"),
            memory_used_bytes: median("memory_used_bytes"),
            requests_failed: (!failed.is_empty()).then(|| failed.iter().sum()),
            tokens_per_accepted: arm.tokens_per_accepted.clone(),
            cost_per_accepted_usd: arm.side.cost_per_accepted_usd.clone(),
            answer: report.answer(&arm.name),
        }
    })
}

impl Scoreboard {
    /// For people.
    pub fn doc(&self) -> Doc {
        let mut doc = Doc::new();
        doc.title(say::heading(self.dataset, &format!("Scoreboard: {} runs", self.dataset)));
        if let Some(warning) = self.warning {
            doc.warning(warning);
        }
        if self.rows.is_empty() {
            doc.text("No experiment has runs yet.");
        }
        let mut table = Table::new(&[
            "experiment",
            "arm",
            "role",
            ">accepted",
            "success",
            ">repetitions",
            "metric",
            "median",
            "times better",
            "answer",
        ]);
        let mut more = Table::new(&[
            "experiment",
            "arm",
            ">accepted",
            ">agents, peak",
            ">tokens/s, all agents",
            ">tokens/s, each agent",
            ">from the cache",
            ">processors",
            ">memory, the most",
            ">failed requests",
            ">tokens/accepted",
            ">cost/accepted",
            ">mean, failures inside",
        ]);
        let or_unknown = |metric: &str, value: Option<f64>| {
            value.map_or_else(|| say::UNKNOWN.to_owned(), |value| say::number(metric, value))
        };
        for row in &self.rows {
            let accepted = format!("{} of {}", row.accepted, row.runs);
            table.row(vec![
                row.experiment.to_string(),
                row.arm.clone(),
                role(row.role).to_owned(),
                accepted.clone(),
                say::interval(row.success.as_ref(), say::percent),
                row.repetitions.to_string(),
                row.metric.clone(),
                row.interval.as_ref().map_or_else(
                    || or_unknown(&row.metric, row.median),
                    |one| say::interval(Some(one), |value| say::number(&row.metric, value)),
                ),
                match row.role {
                    Some(Role::Baseline) => "the baseline".to_owned(),
                    _ => say::interval(row.speedup.as_ref(), say::times),
                },
                match row.answer {
                    Some(Answer::Adopt) => "adopt".to_owned(),
                    Some(Answer::Reject) => "reject".to_owned(),
                    Some(Answer::NotEnough) => "not enough".to_owned(),
                    None => String::new(),
                },
            ]);
            more.row(vec![
                row.experiment.to_string(),
                row.arm.clone(),
                accepted,
                or_unknown("agents_peak", row.agents_peak),
                or_unknown("tps_task", row.tps_task),
                or_unknown("tps_active", row.tps_active),
                or_unknown("cache_share", row.cache_share),
                or_unknown("cpu_ratio", row.cpu_ratio),
                or_unknown("memory_used_bytes", row.memory_used_bytes),
                or_unknown("requests_failed", row.requests_failed),
                say::observed("tokens", &row.tokens_per_accepted),
                say::observed("cost_usd", &row.cost_per_accepted_usd),
                say::observed("rmst_ms", &row.rmst_ms),
            ]);
        }
        doc.table(&say::heading(self.dataset, "Every arm"), table);
        doc.table(&say::heading(self.dataset, "What they used"), more);
        if self.alone > 0 {
            doc.text(format!("Of no experiment, and so not here: {}.", say::many(self.alone, "run")));
        }
        doc
    }
}
