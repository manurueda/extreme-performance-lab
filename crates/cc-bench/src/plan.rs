//! What will run, in which order, for how long at most and for how much at most.

use crate::experiments::Loaded;
use crate::{permissions, spends};
use anyhow::{Result, bail};
use lab_core::experiment::{Mode, Schedule, Workload};
use lab_core::run::{Cache, Dataset};
use lab_core::task::Split;
use lab_core::{ExperimentId, TaskId};
use lab_stats::design::{self, Slot};
use serde::Serialize;
use std::collections::BTreeSet;

/// With fewer blocks than this nobody can answer.
const FEWEST_BLOCKS: u32 = 5;

/// How much of a long order fits on a screen with what is said above it. The rest is in the JSON.
const SHOWN: usize = 40;

/// What somebody wants of an experiment. If they say nothing, everything that runs by itself, with the tasks to develop
/// with.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct Choice {
    /// Only this arm or this task. It can be said several times.
    #[arg(long, value_name = "ARM|TASK")]
    pub only: Vec<String>,
    /// This arm or this level too, that only runs if somebody asks for it. It can be said several times.
    #[arg(long, value_name = "ARM|LEVEL")]
    pub with: Vec<String>,
    /// The reserved tasks and no others. They are for the end, once, when what is going to be adopted does not change any
    /// more.
    #[arg(long)]
    pub reserved: bool,
    /// Only so many blocks, from the first one. To look at it, before `--resume` goes on with the others.
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
    pub blocks: Option<u32>,
}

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
    /// What only runs if somebody asks for it, and nobody has: the names that `--with` takes.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub if_asked: Vec<String>,
    /// The reserved tasks that are not in here, because nobody has said `--reserved`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reserved: Vec<TaskId>,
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

/// The levels of an arm that only run if somebody asks, by their names, or the arm itself if somebody wrote it.
fn waits_for(loaded: &Loaded, arm: usize) -> Vec<&str> {
    let one = &loaded.arms[arm];
    if !one.arm.if_asked {
        return Vec::new();
    }
    let levels = loaded.experiment.factors.iter().zip(&one.levels).map(|(factor, level)| &factor.levels[*level]);
    let levels: Vec<&str> = levels.filter(|level| level.if_asked).map(|level| level.name.as_str()).collect();
    if levels.is_empty() { vec![&one.arm.name] } else { levels }
}

/// Whether this place is for whoever wants this. Without any arm in `only` all of them are, and so it is with the tasks.
pub fn wanted(loaded: &Loaded, choice: &Choice, slot: &Slot) -> bool {
    let is_arm = |one: &&String| loaded.arms.iter().any(|arm| arm.arm.name == **one);
    let (arms, tasks): (Vec<_>, Vec<_>) = choice.only.iter().partition(is_arm);
    let arm = &loaded.arms[slot.arm].arm.name;
    let task = loaded.tasks.get(slot.task);
    let is_said = |name: &str| choice.with.iter().any(|one| one == name);
    let asked = arms.contains(&arm) || is_said(arm) || waits_for(loaded, slot.arm).into_iter().all(is_said);
    asked
        && (arms.is_empty() || arms.contains(&arm))
        && (tasks.is_empty() || tasks.iter().any(|one| task.is_some_and(|task| task.id.as_str() == *one)))
        && task.is_none_or(|task| (task.split == Split::Reserved) == choice.reserved)
        && choice.blocks.is_none_or(|blocks| slot.block < blocks)
}

/// The reserved tasks of an experiment, if somebody can have what they want of it. A result that somebody has looked at
/// says nothing any more, so nobody runs one of these without having said it.
fn reserved(loaded: &Loaded, choice: &Choice) -> Result<Vec<TaskId>> {
    let id = &loaded.experiment.id;
    let of = |split: Split| loaded.tasks.iter().filter(move |task| task.split == split).map(|task| task.id.clone());
    let (reserved, others): (Vec<_>, Vec<_>) = (of(Split::Reserved).collect(), of(Split::Development).collect());
    let named =
        |tasks: &[TaskId]| tasks.iter().find(|task| choice.only.iter().any(|one| one == task.as_str())).cloned();
    let when = "--reserved, once, when what is going to be adopted does not change any more";
    if choice.reserved {
        if reserved.is_empty() {
            bail!("{id} has no reserved tasks");
        }
        if let Some(task) = named(&others) {
            bail!("{task} is not reserved, and --reserved is only for those that are");
        }
        return Ok(Vec::new());
    }
    if let Some(task) = named(&reserved) {
        bail!("{task} is reserved. It runs with {when}");
    }
    if others.is_empty() && !reserved.is_empty() {
        bail!("all the tasks of {id} are reserved. They run with {when}");
    }
    Ok(reserved)
}

/// How many at once, growing and each one once.
pub fn ladder(copies: &[u32]) -> Vec<u32> {
    let mut all = copies.to_vec();
    all.sort_unstable();
    all.dedup();
    all
}

impl Plan {
    /// The plan of an experiment, or of what somebody wants of it.
    pub fn of(loaded: &Loaded, choice: &Choice) -> Result<Self> {
        let experiment = &loaded.experiment;
        let Choice { only, with, .. } = choice;
        let there = |one: &String| {
            loaded.arms.iter().any(|arm| arm.arm.name == *one)
                || loaded.tasks.iter().any(|task| task.id.as_str() == one)
        };
        if let Some(nobody) = only.iter().find(|one| !there(one)) {
            bail!("{} has no arm and no task called `{nobody}`", experiment.id);
        }
        let mut waiting: Vec<&str> = Vec::new();
        for (at, one) in loaded.arms.iter().enumerate().filter(|(_, one)| one.arm.if_asked) {
            let names = [waits_for(loaded, at), vec![one.arm.name.as_str()]].concat();
            waiting.extend(names.into_iter().filter(|name| !waiting.contains(name)).collect::<Vec<_>>());
        }
        if let Some(nobody) = with.iter().find(|one| !waiting.contains(&one.as_str())) {
            bail!("nothing of {} waits for somebody to ask for `{nobody}`", experiment.id);
        }
        let reserved = reserved(loaded, choice)?;
        let order: Vec<Line> = slots(loaded)?
            .into_iter()
            .filter(|slot| wanted(loaded, choice, slot))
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
        let blocks = choice.blocks.map_or(blocks, |some| some.min(blocks));
        let mut warnings = Vec::new();
        if blocks < FEWEST_BLOCKS {
            let many = if blocks == 1 { "one block".to_owned() } else { format!("{blocks} blocks") };
            warnings.push(format!("with {many} the answer will always be that there is not enough"));
        }
        if let Workload::Claude { .. } = &experiment.workload {
            let tasks: BTreeSet<_> = order.iter().filter_map(|line| line.task.as_ref()).collect();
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
                if let Some(terminal) = claude.terminal {
                    let name_of = terminal.name();
                    warnings.push(format!("`{name}` is left out if {name_of} cannot be opened here"));
                    if terminal.has_window() {
                        warnings.push(format!(
                            "`{name}` opens a window of {name_of} for each run, and it takes the keyboard: what somebody \
                             types meanwhile goes to Claude Code"
                        ));
                    }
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
        if let Workload::Probe { needs, .. } = &experiment.workload
            && !needs.is_empty()
        {
            warnings.push(format!("an arm is left out if `{}` says that something is missing", needs.join(" ")));
        }
        for (at, one) in loaded.arms.iter().enumerate() {
            if let Err(problem) = loaded.plugins(at)
                && order.iter().any(|line| line.arm == one.arm.name)
            {
                warnings.push(format!("it does not run as it is: {problem:#}"));
            }
        }
        let mut if_asked: Vec<String> = Vec::new();
        for (at, one) in loaded.arms.iter().enumerate() {
            let is_there = only.contains(&one.arm.name) || with.contains(&one.arm.name);
            let missing =
                waits_for(loaded, at).into_iter().filter(|name| !is_there && !with.iter().any(|one| one == name));
            for name in missing {
                if !if_asked.iter().any(|one| one == name) {
                    if_asked.push(name.to_owned());
                }
            }
        }
        let asks = experiment.workload.claude().is_some() || spends::hidden(loaded);
        let mut without_permissions = permissions::without(loaded);
        without_permissions.retain(|arm| order.iter().any(|line| line.arm == *arm));
        Ok(Self {
            experiment: experiment.id.clone(),
            title: experiment.title.clone(),
            dataset,
            costs: asks && dataset == Dataset::Real,
            without_permissions,
            runs: runs.sum(),
            longest_s: order.iter().map(|line| line.longest_s + rest_s).sum(),
            warnings,
            if_asked,
            reserved,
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
        let copies: BTreeSet<u32> = self.order.iter().flat_map(|line| line.copies.iter().copied()).collect();
        if copies.len() > 1 {
            let _ = writeln!(
                text,
                "  in each block it goes up from {} at once, and stops when more of them get no more done, nobody can \
                 work, or the machine is full",
                copies.first().unwrap_or(&1)
            );
        }
        if !self.if_asked.is_empty() {
            let names: Vec<_> = self.if_asked.iter().map(|name| format!("--with \"{name}\"")).collect();
            let _ = writeln!(text, "  only if somebody asks, and not in here: {}", names.join(", "));
        }
        if !self.reserved.is_empty() {
            let names: Vec<_> = self.reserved.iter().map(ToString::to_string).collect();
            let _ = writeln!(
                text,
                "  reserved, and not in here: {}. --reserved runs them, once, when nothing changes any more",
                names.join(", ")
            );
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
