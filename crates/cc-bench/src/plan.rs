//! What will run, in which order, for how long at most and for how much at most.

use crate::experiments::Loaded;
use crate::{permissions, spends};
use anyhow::Result;
use lab_core::experiment::{Mode, Schedule, Workload};
use lab_core::run::{Cache, Dataset};
use lab_core::{ExperimentId, TaskId};
use lab_stats::design::{self, Slot};
use serde::Serialize;

/// With fewer blocks than this nobody can answer.
const FEWEST_BLOCKS: u32 = 5;

/// How much of a long order fits on a screen with what is said above it. The rest is in the JSON.
const SHOWN: usize = 40;

/// One place in the order, with its names.
#[derive(Debug, Clone, Serialize)]
pub struct Line {
    /// Its place.
    pub order: u32,
    /// Its block.
    pub block: u32,
    /// The arm.
    pub arm: String,
    /// The task, if there is one.
    pub task: Option<TaskId>,
    /// Whether the caches have something.
    pub cache: Cache,
    /// How many at once. For load, one number after another until the machine has enough.
    pub copies: Vec<u32>,
    /// Only to warm up, and then thrown away.
    pub warmup: bool,
    /// The longest that it can take, without its preparation.
    pub longest_s: f64,
}

/// What will run.
#[derive(Debug, Clone, Serialize)]
pub struct Plan {
    /// The experiment.
    pub experiment: ExperimentId,
    /// What it is about.
    pub title: String,
    /// Whether the real provider answers.
    pub dataset: Dataset,
    /// Whether it starts Claude Code with the real provider, which somebody pays.
    pub costs: bool,
    /// The arms that ask the real provider and let Claude Code do anything on this computer without asking.
    pub without_permissions: Vec<String>,
    /// How many runs there are, with those to warm up.
    pub runs: u64,
    /// The longest that all of it can take, with the rests and without the preparation of each run.
    pub longest_s: f64,
    /// What somebody who wants an answer should know before.
    pub warnings: Vec<String>,
    /// The order.
    pub order: Vec<Line>,
}

/// The order of an experiment. For load, how many run at once is not drawn: it grows.
pub fn slots(loaded: &Loaded) -> Result<Vec<Slot>> {
    let experiment = &loaded.experiment;
    let copies = match &experiment.workload {
        Workload::Claude { copies, .. } => copies.as_slice(),
        _ => &[],
    };
    Ok(design::schedule(&experiment.schedule, loaded.arms.len(), loaded.tasks.len(), copies)?)
}

/// How many at once, growing and each one once.
pub fn ladder(copies: &[u32]) -> Vec<u32> {
    let mut all = copies.to_vec();
    all.sort_unstable();
    all.dedup();
    all
}

impl Plan {
    /// The plan of an experiment.
    pub fn of(loaded: &Loaded) -> Result<Self> {
        let experiment = &loaded.experiment;
        let order: Vec<Line> = slots(loaded)?
            .into_iter()
            .map(|slot| {
                let task = loaded.tasks.get(slot.task);
                let copies = match &experiment.workload {
                    Workload::Load { copies, .. } => ladder(copies),
                    _ => vec![slot.copies],
                };
                Line {
                    order: slot.order,
                    block: slot.block,
                    arm: loaded.arms[slot.arm].arm.name.clone(),
                    task: task.map(|task| task.id.clone()),
                    cache: slot.cache,
                    warmup: slot.warmup,
                    longest_s: loaded.horizon_s(task)
                        * if matches!(experiment.workload, Workload::Load { .. }) { copies.len() as f64 } else { 1.0 },
                    copies,
                }
            })
            .collect();
        let runs = order.iter().map(|line| match &experiment.workload {
            Workload::Load { .. } => line.copies.len() as u64,
            _ => line.copies.iter().map(|copies| u64::from(*copies)).sum(),
        });
        let dataset = loaded.dataset()?;
        let Schedule { rest_s, blocks, .. } = experiment.schedule;
        let mut warnings = Vec::new();
        if blocks < FEWEST_BLOCKS {
            warnings.push(format!("with {blocks} blocks the answer will always be that there is not enough"));
        }
        if let Workload::Claude { tasks, .. } = &experiment.workload {
            let each = u64::from(blocks) * tasks.len() as u64;
            let margin = experiment.decision.quality_margin;
            if let Some(wanted) = design::runs_to_show_quality(1.0, margin, experiment.decision.confidence)
                && wanted > each
            {
                warnings.push(format!(
                    "to show that the quality is not worse by {:.0}% it takes {wanted} runs of each arm even if none \
                     fails, and there are {each}",
                    margin * 100.0
                ));
            }
        }
        if experiment.workload.claude().is_some() {
            for (at, one) in loaded.arms.iter().enumerate() {
                let (claude, name) = (loaded.claude(at), &one.arm.name);
                if claude.permission_mode.is_none() {
                    warnings.push(format!(
                        "`{name}` does not say `permission_mode`, so what needs a permission is not allowed"
                    ));
                }
                if claude.mode == Some(Mode::Interactive) && dataset == Dataset::Real {
                    warnings.push(format!(
                        "`{name}` runs in a terminal, where Claude Code takes no limit: what is spent is only looked at \
                         between runs"
                    ));
                }
            }
        }
        warnings.extend(spends::warnings(loaded));
        let asks = experiment.workload.claude().is_some() || spends::hidden(loaded);
        Ok(Self {
            experiment: experiment.id.clone(),
            title: experiment.title.clone(),
            dataset,
            costs: asks && dataset == Dataset::Real,
            without_permissions: permissions::without(loaded),
            runs: runs.sum(),
            longest_s: order.iter().map(|line| line.longest_s + rest_s).sum(),
            warnings,
            order,
        })
    }

    /// The plan in words, with the order or without it. `limit` is what somebody wants to spend at most.
    pub fn say(&self, whole: bool, limit: Option<f64>) -> String {
        use std::fmt::Write;
        let mut text = format!("{}  {}\n", self.experiment, self.title);
        let kind = match (self.dataset, self.costs) {
            (Dataset::Simulated, _) => "simulated: our provider answers, and nobody pays",
            (_, true) => "real: the provider answers, and somebody pays",
            (_, false) => "real: programs of this machine, and nobody pays",
        };
        let _ = writeln!(text, "  {kind}");
        let _ = writeln!(text, "  {} runs, {} at most, without preparing them", self.runs, span(self.longest_s));
        if self.costs {
            let most = match limit {
                Some(limit) => format!(
                    "  {limit:.2} USD at most, and what the last answers cost that were on their way when it is reached"
                ),
                None => "  nobody can say how much it costs at most without --limit-usd".to_owned(),
            };
            let _ = writeln!(text, "{most}");
        }
        if !self.without_permissions.is_empty() {
            let (what, option) = (permissions::meaning(&self.without_permissions), permissions::OPTION);
            let _ = writeln!(text, "  DANGER: {what}. It only runs with {option}");
        }
        for warning in &self.warnings {
            let _ = writeln!(text, "  warning: {warning}");
        }
        if whole {
            let _ = writeln!(text, "\n  order  block  cache  at once  arm");
            // One line more would not be worth a line that says that there is one more.
            let shown = if self.order.len() > SHOWN + 1 { SHOWN } else { self.order.len() };
            for line in &self.order[..shown] {
                let copies: Vec<_> = line.copies.iter().map(u32::to_string).collect();
                let cache = if line.cache == Cache::Cold { "cold" } else { "warm" };
                let task = line.task.as_ref().map(|task| format!(" · {task}")).unwrap_or_default();
                let warmup = if line.warmup { " (to warm up)" } else { "" };
                let (order, block, copies, arm) = (line.order, line.block, copies.join(","), &line.arm);
                let _ = writeln!(text, "  {order:>5}  {block:>5}  {cache:<5}  {copies:<7}  {arm}{task}{warmup}");
            }
            if shown < self.order.len() {
                let _ = writeln!(text, "      … and {} more. With --json they are all there", self.order.len() - shown);
            }
        }
        text
    }
}

/// A time as people say it.
pub fn span(seconds: f64) -> String {
    match seconds {
        s if s < 120.0 => format!("{s:.0} s"),
        s if s < 7200.0 => format!("{:.0} min", s / 60.0),
        s => format!("{:.1} h", s / 3600.0),
    }
}
