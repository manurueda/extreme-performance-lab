//! Runs an experiment: one place of its order after another, writing down each run when it ends, whatever its end was.

use crate::claude;
use crate::climb::{self, Below};
use crate::command::{self, Place, Programs};
use crate::copy::Places;
use crate::experiments::Loaded;
use crate::files::Scratch;
use crate::load::{self, Climb};
use crate::long;
use crate::network::around;
use crate::own_lab;
use crate::plan::{Choice, Plan, ladder, slots, wanted};
use crate::program;
use crate::record::{self, EXPERIMENT, Found, Going, Which};
use crate::simulate::Played;
use crate::stop::Stop;
use crate::{permissions, spends};
use anyhow::{Context, Result, bail};
use cc_host::Sampler;
use lab_core::clock::{Clock, SystemClock};
use lab_core::environment::Environment;
use lab_core::event::{Body, HostSample};
use lab_core::experiment::{Arm, Experiment, Schedule, Workload, fill};
use lab_core::lab::Lab;
use lab_core::private::{scrub, sha256};
use lab_core::run::{Cache, Dataset, Outcome, RunRecord};
use lab_core::say;
use lab_core::task::{Split, Task};
use lab_core::{ExperimentId, Observed, TaskId};
use lab_stats::design::Slot;
use lab_store::conversation;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

/// The tools whose version is written down, if they are there and somebody uses them or could.
const TOOLS: [&str; 20] = [
    "git",
    "rustc",
    "cargo",
    "node",
    "python3",
    "go",
    "rg",
    "zsh",
    "bash",
    "fish",
    "nu",
    "tmux",
    "zellij",
    "sccache",
    "cargo-nextest",
    "rust-analyzer",
    "ast-grep",
    "fd",
    "hyperfine",
    "uv",
];
/// Without these no task runs, so they are always written down.
const ALWAYS: usize = 5;
/// The fingerprint of the task, in the folder of the run.
const TASK: &str = "task.txt";
/// Why a run does not count that ended well next to one that we stopped.
const TOGETHER: &str = "it ran at once with others that we stopped, so all of them have to run again";
/// A program that ends before this is not looked at while it runs: looking would be a large part of it.
const LONG_ENOUGH: Duration = Duration::from_secs(1);
/// And then the machine is looked at this often.
const EACH: Duration = Duration::from_millis(500);
/// How long a machine that is full has to get over it. Perhaps what filled it has just ended.
const TO_GET_OVER_IT: Duration = Duration::from_secs(120);

/// How long whoever says what is here may take.
const NEEDS: Duration = Duration::from_secs(60);

/// What somebody who runs an experiment says.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Go on with what is missing.
    pub resume: bool,
    /// Which arms and tasks.
    pub choice: Choice,
    /// Somebody said that they want to pay.
    pub spend: bool,
    /// Somebody said that Claude Code may do anything on this computer, if an arm lets it.
    pub without_permissions: bool,
    /// How much at most, in all the runs of this time.
    pub limit_usd: Option<f64>,
    /// Somebody looks for a problem, so what Claude Code was told and answered stays in the folders of these runs.
    pub keep_conversation: bool,
    /// In the place of the moments at which the experiment cuts a long session: a cut comes when this file is there, and
    /// the file goes. For tests, that want a cut at one exact moment and cannot wait for a clock. No command has it.
    pub cut_when: Option<PathBuf>,
    /// The machine is full while this file is there. For tests, that cannot fill one. No command has it.
    pub full_when: Option<PathBuf>,
}

/// What happened with an experiment.
#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    /// Which one.
    pub experiment: ExperimentId,
    /// Whether the real provider answered.
    pub dataset: Dataset,
    /// How many runs were written down now.
    pub runs: u64,
    /// Those that were accepted.
    pub accepted: u64,
    /// Those that cannot be compared with the others.
    pub with_problems: u64,
    /// How many were there already.
    pub before: u64,
    /// Why it ended before its end, if it did.
    pub ended_early: Option<String>,
    /// What was spent now, as far as it is known.
    pub spent_usd: f64,
    /// How many runs do not say what they cost. For the limit they count as much as the dearest one.
    pub unknown_costs: u64,
    /// The arms that were left out because something that they need is not here, and what that is.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub left_out: BTreeMap<String, String>,
    /// The commands that begin the reviews that the experiment wants and nobody has done.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reviews: Vec<String>,
}

/// What everybody who runs something needs.
#[derive(Debug)]
pub(crate) struct Here<'a> {
    /// See [`Options::cut_when`].
    pub cut_when: Option<&'a Path>,
    /// See [`Options::full_when`].
    full_when: Option<&'a Path>,
    pub lab: &'a Lab,
    pub loaded: &'a Loaded,
    pub places: &'a Places,
    pub stop: &'a Stop,
    pub dataset: Dataset,
    /// See [`Options::keep_conversation`].
    keep_conversation: bool,
    tools: Vec<&'static str>,
    /// The fingerprint of everything that each task has.
    tasks: BTreeMap<TaskId, String>,
    /// Where the folder of configuration is of programs that start Claude Code with our provider.
    configuration: Scratch,
    /// What the programs are that somebody measures.
    programs: Programs,
}

impl Here<'_> {
    /// Where we are, now.
    pub fn environment(&self) -> Environment {
        cc_host::environment(self.lab, &self.tools)
    }

    /// The folder where runs go. Those to warm up go somewhere that is thrown away.
    pub fn begin(&self, which: &Which, warmup: Option<&Path>) -> Result<Going> {
        let mut going = match warmup {
            Some(folder) => Going::begin_in(folder, which.clone(), &self.loaded.experiment),
            None => Going::begin(self.lab, which.clone(), &self.loaded.experiment),
        }?;
        // What warms up is thrown away whole.
        if warmup.is_none() {
            going.conversation(self.lab, self.stays(&which.arm))?;
        }
        // Its print goes into the record with those of the other files, and stays there when they are deleted.
        if let Some(print) = which.task.as_ref().and_then(|(task, _)| self.tasks.get(task)) {
            lab_core::jsonl::replace(&going.folder.join(TASK), print.as_bytes())?;
        }
        Ok(going)
    }

    /// Why everything that a run of this arm leaves stays when it ends. Nothing if there is a conversation that goes.
    pub fn stays(&self, arm: &str) -> Option<&'static str> {
        if self.keep_conversation || self.lab.config.keep.conversation {
            return Some("somebody asked for the conversation to stay");
        }
        let one = self.loaded.arms.iter().map(|one| &one.arm).find(|one| one.name == arm);
        let starts = |arm: &Arm| spends::commands_of(self.loaded, arm).iter().any(|words| spends::starts_claude(words));
        let alone = self.loaded.scenario().is_none()
            && !matches!(self.loaded.experiment.workload, Workload::Claude { .. } | Workload::Long { .. });
        (alone && !one.is_some_and(starts)).then_some("nothing here starts Claude Code")
    }

    /// Why nothing should run now, if the machine does not get over it by itself.
    fn full(&self, sampler: &mut Sampler) -> Option<&'static str> {
        let mut why = climb::full_now(sampler, self.full_when)?;
        eprintln!("  {why}, so the next run waits, {} s at most", TO_GET_OVER_IT.as_secs());
        let until = Instant::now() + TO_GET_OVER_IT;
        while !self.stop.asked() && Instant::now() < until {
            rest(Duration::from_secs(1), self.stop);
            why = climb::full_now(sampler, self.full_when)?;
        }
        Some(why)
    }
}

/// Ends whoever is still there of a program that was killed, and sends away what it left and what a session leaves that
/// goes on another day.
fn sweep(lab: &Lab) {
    let left = own_lab::end_left(lab);
    if left > 0 {
        eprintln!("cc-bench: {} of a run that did not end well still worked, and now not", say::many(left, "program"));
    }
    match conversation::sweep(lab) {
        Ok(left) => left.problems.iter().for_each(|problem| eprintln!("cc-bench: {problem}")),
        Err(problem) => eprintln!("cc-bench: what other runs left cannot be looked at: {problem}"),
    }
}

/// What is the same in all the runs of an experiment, or has to be said.
#[derive(Debug, Default)]
struct Seen {
    first: Option<Environment>,
    of_arm: BTreeMap<String, Environment>,
}

impl Seen {
    /// Why a run cannot be compared with those before it: something is not the same, and nobody said that it would not.
    /// `varies` is what may change inside of an arm, and `between` what may from one arm to another.
    fn differences(&mut self, arm: &str, now: &Environment, varies: &[String], between: &[&str]) -> Vec<String> {
        let varies: Vec<&str> = varies.iter().map(String::as_str).collect();
        let mut problems = BTreeSet::new();
        let mut look = |before: &Environment, whose: &str, allowed: &[&str]| {
            for one in before.differences(now, allowed) {
                problems.insert((
                    one.what.clone(),
                    format!("{} is {} and was {} in the first run {whose}", one.what, one.other, one.one),
                ));
            }
        };
        if let Some(before) = self.of_arm.get(arm) {
            look(before, "of this arm", &varies);
        }
        if let Some(before) = &self.first {
            look(before, "of all", between);
        }
        self.remember(arm, now);
        // One line for each thing.
        let mut said = BTreeSet::new();
        problems.into_iter().filter(|(what, _)| said.insert(what.clone())).map(|(_, text)| text).collect()
    }

    fn remember(&mut self, arm: &str, environment: &Environment) {
        self.first.get_or_insert_with(|| environment.clone());
        self.of_arm.entry(arm.to_owned()).or_insert_with(|| environment.clone());
    }
}

/// What was spent, for those who do not want to spend more.
#[derive(Debug)]
struct Purse {
    limit: Option<f64>,
    spent: f64,
    dearest: f64,
    unknown: u64,
}

impl Purse {
    fn pay(&mut self, record: &RunRecord) {
        match record.cost_usd.value() {
            Some(cost) => {
                self.spent += cost;
                self.dearest = self.dearest.max(*cost);
            }
            None => self.unknown += 1,
        }
    }

    /// What is left. If some run does not say what it cost, it could have been as much as the dearest one.
    fn left(&self) -> Option<f64> {
        self.limit.map(|limit| limit - self.spent - self.unknown as f64 * self.dearest)
    }
}

/// What somebody has to say before an experiment runs, and has not: that they want to pay, how much, and that Claude Code
/// may do anything on this computer. It is asked each time, also to go on.
pub fn consent(loaded: &Loaded, plan: &Plan, options: &Options) -> Result<()> {
    let experiment = &loaded.experiment;
    if plan.costs {
        if !options.spend {
            bail!("{} asks the real provider, and somebody pays. If that is what you want, say --spend", experiment.id);
        }
        if options.limit_usd.is_none() {
            bail!("say how much {} may cost at most, with --limit-usd", experiment.id);
        }
        if let Some(why) = spends::silent(loaded) {
            bail!("{} cannot run: {why}", experiment.id);
        }
    }
    if !plan.without_permissions.is_empty() && !options.without_permissions {
        let (what, option) = (permissions::meaning(&plan.without_permissions), permissions::OPTION);
        bail!("{} does not run: {what}. If that is what you want here, say {option} too", experiment.id);
    }
    Ok(())
}

/// Runs what is missing of an experiment. `tell` hears each record as soon as it is written.
pub fn run(
    lab: &Lab,
    loaded: &Loaded,
    places: &Places,
    options: &Options,
    stop: &Stop,
    tell: impl FnMut(&RunRecord),
) -> Result<Summary> {
    let Some(_alone) = lab.alone()? else {
        bail!("another experiment is running in this lab, and it would notice us");
    };
    sweep(lab);
    let summary = run_alone(lab, loaded, places, options, stop, tell);
    // However it ended, nothing else goes on.
    sweep(lab);
    summary
}

fn run_alone(
    lab: &Lab,
    loaded: &Loaded,
    places: &Places,
    options: &Options,
    stop: &Stop,
    mut tell: impl FnMut(&RunRecord),
) -> Result<Summary> {
    let plan = Plan::of(loaded, &options.choice)?;
    let experiment = &loaded.experiment;
    consent(loaded, &plan, options)?;
    if experiment.workload.claude().is_some() {
        let cold = experiment.schedule.cache.contains(&Cache::Cold);
        let runs = |arm: &usize| plan.order.iter().any(|line| line.arm == loaded.arms[*arm].arm.name);
        (0..loaded.arms.len()).filter(runs).try_for_each(|arm| claude::preflight(loaded, arm, cold))?;
    }
    if !lab.config.encrypt_to.is_empty() {
        lab_store::away::ready(lab)?;
    }
    let paused = long::state::unfinished(lab, &experiment.id)?;
    for (folder, _) in &paused {
        same_experiment(folder, experiment)?;
    }
    if !paused.is_empty() && !options.resume {
        bail!("{} has a session that was stopped. --resume goes on with it", experiment.id);
    }

    let records = record::of(lab, &experiment.id)?;
    // The reserved tasks and the others are measured one after the other, and neither goes on with the other.
    let of_these = |record: &RunRecord| (record.split == Some(Split::Reserved)) == options.choice.reserved;
    let before = records.iter().filter(|(_, record)| of_these(record)).count();
    if before > 0 && !options.resume {
        bail!("{} has {before} runs already. --resume goes on with what is missing", experiment.id);
    }
    let mut prints = BTreeMap::new();
    for task in &loaded.tasks {
        prints.insert(task.id.clone(), crate::tasks::fingerprint(task)?);
    }
    let mut seen = Seen::default();
    for (folder, record) in &records {
        same_experiment(folder, experiment)?;
        same_task(record, &prints)?;
        if record.valid() {
            seen.remember(&record.arm, &record.environment);
        }
    }
    let mut order: Vec<Slot> = slots(loaded)?;
    for (_, record) in &records {
        same_place(record, loaded, &order)?;
    }
    let done: Vec<&RunRecord> =
        records.iter().map(|(_, record)| record).filter(|one| of_these(one) && is_done(one)).collect();

    let here = Here {
        cut_when: options.cut_when.as_deref(),
        full_when: options.full_when.as_deref(),
        lab,
        loaded,
        places,
        stop,
        dataset: plan.dataset,
        keep_conversation: options.keep_conversation,
        tools: tools(loaded),
        tasks: prints,
        configuration: places.scratch()?,
        programs: Programs::default(),
    };
    let mut purse = Purse { limit: options.limit_usd.filter(|_| plan.costs), spent: 0.0, dearest: 0.0, unknown: 0 };
    let mut summary = Summary {
        experiment: experiment.id.clone(),
        dataset: plan.dataset,
        runs: 0,
        accepted: 0,
        with_problems: 0,
        before: done.len() as u64,
        ended_early: None,
        spent_usd: 0.0,
        unknown_costs: 0,
        left_out: BTreeMap::new(),
        reviews: Vec::new(),
    };
    order.retain(|slot| wanted(loaded, &options.choice, slot));
    summary.left_out = missing_here(&here, &order)?;
    for (arm, why) in &summary.left_out {
        eprintln!("  `{arm}` is left out: {why}");
    }
    order.retain(|slot| !summary.left_out.contains_key(&loaded.arms[slot.arm].arm.name));
    let missing = |slot: &Slot| slot.warmup || !levels(loaded, slot, &done).is_empty();
    // Whoever has nothing left to measure does not warm up either.
    let nothing_left = !order.iter().any(|slot| !slot.warmup && missing(slot));
    let mut sampler = Sampler::new(lab.root());
    let (mut in_a_row, mut rested) = (0_u32, true);
    let (hidden, mut nobody_says) = (spends::hidden(loaded), false);
    // What has run now in this block, for the levels above.
    let mut now: Vec<RunRecord> = Vec::new();
    for slot in order.iter().filter(|slot| !nothing_left && missing(slot)) {
        now.retain(|record| record.block == slot.block);
        if !slot.warmup && climb::is_over(loaded, slot, &now) {
            continue;
        }
        if !std::mem::take(&mut rested) {
            rest(Duration::from_secs_f64(experiment.schedule.rest_s), stop);
        }
        let why = if stop.asked() {
            Some("somebody said stop".to_owned())
        } else if purse.left().is_some_and(|left| left <= 0.0) {
            Some(format!("the {:.2} USD are spent", purse.limit.unwrap_or_default()))
        } else {
            here.full(&mut sampler).map(|why| format!("{why}, so what it measured would be about that"))
        };
        if why.is_some() {
            summary.ended_early = why;
            break;
        }
        let left_usd = purse.left();
        let is_below = |record: &&RunRecord| climb::is_of(loaded, slot, record) && record.copies < slot.copies;
        let below: Vec<&RunRecord> = done.iter().copied().chain(&now).filter(is_below).collect();
        let below = Below::of(&below, experiment.schedule.stop_after_failures);
        let mut finish = |going: Going, mut found: Found| -> Result<Outcome> {
            let arm = &loaded.arms[slot.arm].arm.name;
            if !slot.warmup {
                found.problems.extend(seen.differences(
                    arm,
                    &found.environment,
                    &experiment.varies,
                    &experiment.may_differ(),
                ));
            }
            if experiment.workload.claude().is_none() {
                has_what_decides(&mut found, &experiment.metrics.primary);
            }
            let outcome = found.outcome.clone();
            let at = SystemClock.now();
            // The end of the work itself is said by whoever saw it.
            if experiment.workload.claude().is_none() {
                going.event(at, Body::RunFinished { outcome: outcome.clone() })?;
            }
            let record = going.finish(found)?;
            if plan.costs {
                purse.pay(&record);
                nobody_says |= hidden && record.cost_usd.value().is_none();
            }
            if !slot.warmup {
                summary.runs += 1;
                summary.accepted += u64::from(record.outcome.accepted());
                summary.with_problems += u64::from(!record.problems.is_empty());
                tell(&record);
                now.push(record);
            }
            Ok(outcome)
        };
        let ends = slot_ends(&here, slot, &done, below, left_usd, &mut finish)?;
        purse.spent += ends.spent_usd;
        for outcome in &ends.outcomes {
            in_a_row = if matches!(outcome, Outcome::Failed { .. }) { in_a_row + 1 } else { 0 };
        }
        let most = experiment.schedule.stop_after_failures.max(1);
        if stop.asked() {
            summary.ended_early = Some("somebody said stop".to_owned());
        } else if let Some(why) = ends.outcomes.iter().find_map(|outcome| match outcome {
            Outcome::Stopped { why } => Some(why),
            _ => None,
        }) {
            // Whoever goes on with less and less money stops the dear runs, and only the cheap ones count.
            summary.ended_early = Some(why.clone());
        } else if nobody_says {
            summary.ended_early =
                Some("a run did not say what Claude Code cost, so nobody can hold the limit".to_owned());
        } else if in_a_row >= most {
            let why = ends.outcomes.iter().rev().find_map(|outcome| match outcome {
                Outcome::Failed { why } => Some(why.as_str()),
                _ => None,
            });
            let why = why.unwrap_or_default();
            summary.ended_early =
                Some(format!("{in_a_row} runs in a row failed for something that is not their work: {why}"));
        }
        if summary.ended_early.is_some() {
            break;
        }
    }
    summary.spent_usd = purse.spent;
    summary.unknown_costs = purse.unknown;
    if experiment.decision.review && summary.ended_early.is_none() {
        summary.reviews = reviews(lab, experiment)?;
    }
    Ok(summary)
}

/// The arms of these places that cannot run here, and why, as the experiment says that it can be asked, or because
/// their terminal is not there. Nothing has run yet. It is an error if nobody can be asked.
fn missing_here(here: &Here<'_>, order: &[Slot]) -> Result<BTreeMap<String, String>> {
    let mut left_out = BTreeMap::new();
    let arms: BTreeSet<_> = order.iter().map(|slot| slot.arm).collect();
    let needs = match &here.loaded.experiment.workload {
        Workload::Probe { needs, .. } => needs,
        Workload::Claude { .. } => {
            for arm in arms {
                if let Some(terminal) = here.loaded.claude(arm).terminal
                    && let Err(why) = cc_term::window::find(terminal)
                {
                    left_out.insert(here.loaded.arms[arm].arm.name.clone(), why);
                }
            }
            return Ok(left_out);
        }
        _ => return Ok(left_out),
    };
    if needs.is_empty() {
        return Ok(left_out);
    }
    let scratch = here.places.scratch()?;
    let log = scratch.path().join("needs.txt");
    // Several arms ask the same.
    let mut said: BTreeMap<Vec<String>, Option<String>> = BTreeMap::new();
    for arm in arms {
        let arm = &here.loaded.arms[arm].arm;
        let words = fill(needs, &arm.vars);
        let why = match said.get(&words) {
            Some(why) => why.clone(),
            None => {
                let place = Place { folder: here.lab.root(), env: &arm.env, cold: None, simulated: None };
                let file = std::fs::File::create(&log)?;
                let ended = program::run(place.command(&words), file.try_clone()?, file, NEEDS, here.stop);
                let ended = ended.with_context(|| format!("`{}` cannot be asked what is here", words.join(" ")))?;
                let text = program::tail_of(&log, 4_000);
                let last = text.lines().rev().find(|line| !line.trim().is_empty());
                let last =
                    last.map_or_else(|| format!("`{}` {}", words.join(" "), ended.how), |line| line.trim().into());
                let why = (!ended.how.ok()).then(|| scrub(&last).chars().take(300).collect::<String>());
                said.insert(words, why.clone());
                why
            }
        };
        if let Some(why) = why {
            left_out.insert(arm.name.clone(), why);
        }
    }
    Ok(left_out)
}

/// The commands that begin the reviews that are missing.
fn reviews(lab: &Lab, experiment: &Experiment) -> Result<Vec<String>> {
    let records: Vec<RunRecord> = record::of(lab, &experiment.id)?.into_iter().map(|(_, record)| record).collect();
    let done = cc_prompt::done::kept(lab, &experiment.id)?;
    let state = |arms: &[String; 2]| cc_prompt::done::state(&records, arms, &done, experiment.decision.confidence);
    Ok(cc_prompt::done::wanted(experiment)?.iter().filter_map(|arms| state(arms).command()).collect())
}

/// How what was in one place of the order ended.
struct Ends {
    outcomes: Vec<Outcome>,
    /// What was spent in something that has no record yet.
    spent_usd: f64,
}

/// Runs what is in one place of the order. `below` is what this arm did in this block with fewer runs at once.
fn slot_ends(
    here: &Here<'_>,
    slot: &Slot,
    done: &[&RunRecord],
    below: Below,
    left_usd: Option<f64>,
    finish: &mut dyn FnMut(Going, Found) -> Result<Outcome>,
) -> Result<Ends> {
    let loaded = here.loaded;
    let arm = &loaded.arms[slot.arm].arm;
    let scratch = here.places.scratch()?;
    let warmup = scratch.path().join("warmup");
    let warmup = slot.warmup.then_some(warmup.as_path());
    let cold = scratch.path().join("caches");
    if slot.cache == Cache::Cold {
        std::fs::create_dir(&cold)?;
    }
    let cold = (slot.cache == Cache::Cold).then_some(cold.as_path());
    let task = loaded.tasks.get(slot.task);
    let which = |copies: u32, repetition: u32| Which {
        experiment: loaded.experiment.id.clone(),
        dataset: here.dataset,
        arm: arm.name.clone(),
        task: task.map(|task| (task.id.clone(), task.split)),
        block: slot.block,
        repetition,
        order: slot.order,
        cache: slot.cache,
        copies,
        horizon_s: loaded.horizon_s(task),
        critical: task.map(critical).unwrap_or_default(),
    };
    let limit = Duration::from_secs_f64(loaded.horizon_s(task));
    let scenario = loaded.scenario();
    // The first run finds a new folder of configuration, as a cold one always does, and the others what it left.
    let configuration = match cold {
        Some(cold) => cold.join("configuration"),
        None => here.configuration.path().join("configuration"),
    };
    let play = |going: &Going| {
        scenario.as_ref().map(|file| Played::start(file, here.lab.root(), &configuration, going)).transpose()
    };
    let place = Place { folder: here.lab.root(), env: &arm.env, cold, simulated: None };
    let (mut outcomes, mut spent_usd) = (Vec::new(), 0.0);
    match &loaded.experiment.workload {
        Workload::Command { command, prepare, expect, .. } => {
            let going = here.begin(&which(1, slot.block), warmup)?;
            let environment = here.environment();
            let log = going.folder.join("prepare.txt");
            let played = play(&going)?;
            let place = Place { simulated: played.as_ref().map(|played| &played.client), ..place };
            let ready = command::prepare(&fill(prepare, &arm.vars), &place, &log, limit, here.stop);
            let started = SystemClock.now();
            let mut found = Found::new(Outcome::Accepted, started, environment);
            found.outcome = match ready {
                Ok(()) => {
                    let words = fill(command, &arm.vars);
                    let once = || command::once(&words, *expect, &place, &going.folder, limit, here.stop);
                    let ours = played.is_some();
                    let does = |found: &mut Found| watched(here.lab.root(), found, once);
                    let (outcome, measure) = around(&words, arm, ours, here.lab.root(), &mut found, does)?;
                    found.environment.program = here.programs.print(&place.command(&words));
                    numbers(&mut found, &[measure], &going)?;
                    hear(&mut found, &words, &going);
                    outcome
                }
                Err(outcome) => outcome,
            };
            if let Some(played) = played {
                found.problems.extend(played.stop(&going)?);
            }
            outcomes.push(finish(going, found)?);
        }
        Workload::Probe { command, prepare, select, .. } => {
            let going = here.begin(&which(1, slot.block), warmup)?;
            let environment = here.environment();
            let log = going.folder.join("prepare.txt");
            let played = play(&going)?;
            let place = Place { simulated: played.as_ref().map(|played| &played.client), ..place };
            let ready = command::prepare(&fill(prepare, &arm.vars), &place, &log, limit, here.stop);
            let started = SystemClock.now();
            let mut found = Found::new(Outcome::Accepted, started, environment);
            found.outcome = match ready {
                Ok(()) => {
                    let words = fill(command, &arm.vars);
                    let once = || command::probe(&words, &place, &going.folder, limit, here.stop);
                    let ours = played.is_some();
                    let does = |found: &mut Found| watched(here.lab.root(), found, once);
                    let (mut outcome, printed) = around(&words, arm, ours, here.lab.root(), &mut found, does)?;
                    found.environment.program = here.programs.print(&place.command(&words));
                    let labels = filled(select, arm);
                    let measures = command::select(printed, &labels);
                    if outcome.accepted() && measures.is_empty() {
                        let why = format!("it printed no measure with {labels:?}");
                        outcome = Outcome::Failed { why };
                    }
                    numbers(&mut found, &measures, &going)?;
                    through(&mut found, &measures);
                    // The numbers are only of the tries that went well.
                    if let Some(ratio) = command::failed_ratio(&measures) {
                        found.metrics.entry("failed_ratio".to_owned()).or_insert(Observed::Known(ratio));
                    }
                    hear(&mut found, &words, &going);
                    outcome
                }
                Err(outcome) => outcome,
            };
            if let Some(played) = played {
                found.problems.extend(played.stop(&going)?);
            }
            outcomes.push(finish(going, found)?);
        }
        Workload::Load { command, .. } => {
            let words = fill(command, &arm.vars);
            let mut climb = Climb::default();
            let mut enough: Option<(u32, String)> = None;
            for copies in levels(loaded, slot, done) {
                let going = here.begin(&which(copies, slot.block), warmup)?;
                let mut found = Found::new(Outcome::Accepted, SystemClock.now(), here.environment());
                if let Some((at, why)) = &enough {
                    // The first level that nobody tried says why, and there is no need for the others to say it too.
                    found.outcome = Outcome::Stopped { why: why.clone() };
                    found.metric(climb::ENDED, f64::from(*at));
                    finish(going, found)?;
                    break;
                }
                let level = load::level(&words, copies, &place, &going.folder, limit, here.stop)?;
                found.environment.program = here.programs.print(&place.command(&words));
                numbers(&mut found, std::slice::from_ref(&level.measure), &going)?;
                going.event(SystemClock.now(), Body::HostSample(level.machine.clone()))?;
                found.outcome = level.outcome.clone();
                outcomes.push(finish(going, found)?);
                let most = loaded.experiment.schedule.stop_after_failures;
                enough = climb.after(copies, &level, most).map(|why| (copies, why));
                if here.stop.asked() {
                    break;
                }
            }
            // Programs that fail because there are too many of them are what a climb looks for. Only if none ever ran is
            // something wrong with all of it.
            if outcomes.iter().any(Outcome::accepted) {
                outcomes = vec![Outcome::Accepted];
            }
        }
        Workload::Long { .. } => match long::slot(here, slot.arm, which(1, slot.block), left_usd)? {
            long::Ended::Whole(all) => {
                let (going, found) = *all;
                outcomes.push(finish(going, found)?);
            }
            long::Ended::Paused { why, spent_usd: now } => {
                spent_usd = now;
                outcomes.push(Outcome::Stopped { why });
            }
        },
        Workload::Claude { .. } => {
            let task = task.context("there is no task")?;
            let all: Vec<_> =
                (0..slot.copies).map(|copy| which(slot.copies, slot.block * slot.copies + copy)).collect();
            if let Some((at, why)) = below.enough {
                // The first level that nobody tried says why, as one of its runs, and the others above it say nothing.
                let going = here.begin(&all[0], warmup)?;
                let mut found = Found::new(Outcome::Stopped { why }, SystemClock.now(), here.environment());
                found.metric(climb::ENDED, f64::from(at));
                finish(going, found)?;
                return Ok(Ends { outcomes, spent_usd });
            }
            let work = || claude::slot(here, slot.arm, task, &all, warmup, left_usd);
            let all = match slot.copies {
                1 => work(),
                copies => climb::watched(here.lab.root(), here.full_when, copies, here.stop, work),
            }?;
            let too_much = here.stop.over();
            let broken = all.iter().any(|(_, found)| !found.outcome.counts());
            for (going, mut found) in all {
                // Those that ended before we stopped the others are the fast ones.
                if broken && found.outcome.counts() {
                    found.problems.push(TOGETHER.to_owned());
                }
                if let Some(why) = too_much.as_ref().filter(|_| broken) {
                    // It is an answer about this level, and nobody tries it again.
                    found.metric(climb::ENDED, f64::from(slot.copies));
                    if found.outcome == claude::stopped() {
                        found.outcome = Outcome::Stopped { why: why.clone() };
                    }
                }
                outcomes.push(finish(going, found)?);
            }
            // That too many of them fail is what a climb looks for. Only if nobody could ever work is something wrong with
            // all of it.
            if below.worked {
                let is_other = |why: &String| too_much.as_ref() != Some(why);
                outcomes.retain(|outcome| matches!(outcome, Outcome::Stopped { why } if is_other(why)));
            }
        }
    }
    Ok(Ends { outcomes, spent_usd })
}

/// Does it while somebody looks at the whole machine, and writes down how it was: how busy the processors and the graphics
/// processor were, and the most memory. Whatever else ran is in there too, and in each arm the same. If it is over soon,
/// nobody looked.
fn watched<T>(disk: &Path, found: &mut Found, work: impl FnOnce() -> T) -> T {
    let (over, wait) = channel::<()>();
    let (did, samples) = std::thread::scope(|scope| {
        let looks = scope.spawn(move || {
            let mut samples: Vec<HostSample> = Vec::new();
            if wait.recv_timeout(LONG_ENOUGH) == Err(RecvTimeoutError::Timeout) {
                let mut sampler = Sampler::new(disk);
                while wait.recv_timeout(EACH) == Err(RecvTimeoutError::Timeout) {
                    samples.push(sampler.sample());
                }
            }
            samples
        });
        let did = work();
        drop(over);
        (did, looks.join().unwrap_or_default())
    });
    let mean = |of: fn(&HostSample) -> Option<f64>| {
        let all: Vec<f64> = samples.iter().filter_map(of).collect();
        (!all.is_empty()).then(|| lab_stats::describe::mean(&all))
    };
    let most = |of: fn(&HostSample) -> Option<u64>| samples.iter().filter_map(of).max().map(|bytes| bytes as f64);
    for (name, value) in [
        ("cpu_ratio", mean(|one| one.cpu)),
        ("gpu_ratio", mean(|one| one.gpu)),
        ("memory_used_bytes", most(|one| one.memory_used_bytes)),
        ("swap_used_bytes", most(|one| one.swap_used_bytes)),
    ] {
        if let Some(value) = value {
            found.metric(name, value);
        }
    }
    did
}

/// A program that went well and did not say the number that decides has said nothing: a name that is wrong, or several
/// numbers with that name. Whoever finds out after hours has lost them, so it is a failure that is not of the work.
fn has_what_decides(found: &mut Found, primary: &str) {
    if !found.outcome.accepted() || found.metrics.contains_key(primary) {
        return;
    }
    let several =
        found.metrics.keys().find(|name| name.strip_prefix(primary).is_some_and(|rest| rest.starts_with('{')));
    found.outcome = Outcome::Failed {
        why: match several {
            Some(one) => {
                format!("it said several `{primary}`, such as `{one}`, and `select` has to say which one decides")
            }
            None => format!("it did not say `{primary}`, which decides"),
        },
    };
}

/// A probe of the network can go out another way than the rest of this computer, and then who gives that connection is
/// what the probe says. If it went by several, or by one without a name, nobody knows.
fn through(found: &mut Found, measures: &[lab_core::measure::Measure]) {
    let said: BTreeSet<&String> = measures.iter().filter_map(|measure| measure.labels.get("isp")).collect();
    if let Some(one) = said.first() {
        found.environment.isp = Some((*one).clone()).filter(|one| said.len() == 1 && one != "unknown");
    }
}

/// Labels with what an arm says in them.
fn filled(labels: &BTreeMap<String, String>, arm: &Arm) -> BTreeMap<String, String> {
    labels.iter().map(|(name, value)| (name.clone(), fill(std::slice::from_ref(value), &arm.vars).concat())).collect()
}

/// What Claude Code says of itself, if the program started it.
fn hear(found: &mut Found, words: &[String], going: &Going) {
    if spends::starts_claude(words) {
        let said = spends::said(&going.folder.join("stdout.txt"));
        (found.cost_usd, found.usage) = (said.cost_usd, said.usage);
        for (name, value) in said.metrics {
            // What a probe has measured by itself stays.
            found.metrics.entry(name).or_insert(value);
        }
    }
}

/// The checks that nobody may break.
fn critical(task: &Task) -> Vec<String> {
    task.checks.iter().filter(|check| check.critical).map(|check| check.name.clone()).collect()
}

/// Writes down what was measured, and one number for each metric.
fn numbers(found: &mut Found, measures: &[lab_core::measure::Measure], going: &Going) -> Result<()> {
    going.measures(measures)?;
    for (name, value) in command::numbers(measures) {
        found.metric(&name, value);
    }
    Ok(())
}

/// How many at once are missing in this place of the order: one number, or for load those that nobody tried.
fn levels(loaded: &Loaded, slot: &Slot, done: &[&RunRecord]) -> Vec<u32> {
    let mut here = done.iter().filter(|record| record.order == slot.order);
    match &loaded.experiment.workload {
        Workload::Load { copies, .. } => {
            let tried: Vec<_> = here.collect();
            if !slot.warmup && tried.iter().any(|record| record.metrics.contains_key(climb::ENDED)) {
                return Vec::new();
            }
            let missing = |copies: &u32| slot.warmup || !tried.iter().any(|record| record.copies == *copies);
            ladder(copies).into_iter().filter(missing).collect()
        }
        _ if !slot.warmup && here.by_ref().count() >= slot.copies as usize => Vec::new(),
        _ if !slot.warmup && climb::is_over(loaded, slot, done.iter().copied()) => Vec::new(),
        _ => vec![slot.copies],
    }
}

/// Whether a run does not have to be done again. One that we stopped has to, if it was not the end of a climb, and so do
/// those that ran at once with it.
fn is_done(record: &RunRecord) -> bool {
    let alone = !record.problems.iter().any(|problem| problem == TOGETHER);
    record.outcome.counts() && alone || record.metrics.contains_key(climb::ENDED)
}

/// Nobody goes on with a task that is another one now: with other checks, what is accepted is something else.
fn same_task(record: &RunRecord, now: &BTreeMap<TaskId, String>) -> Result<()> {
    let Some(task) = &record.task else { return Ok(()) };
    let (Some(before), Some(now)) = (record.files.get(TASK), now.get(task)) else { return Ok(()) };
    if *before != sha256(now.as_bytes()) {
        bail!(
            "the task {task} has changed since the run {}: what was measured is of another one. Give the new one \
             another id",
            record.run_id
        );
    }
    Ok(())
}

/// Nobody goes on with runs that were in another order, as those of an older version can be: they would be taken for what
/// has their place now.
fn same_place(record: &RunRecord, loaded: &Loaded, order: &[Slot]) -> Result<()> {
    let Some(slot) = order.iter().find(|slot| slot.order == record.order) else { return Ok(()) };
    let climbs = matches!(loaded.experiment.workload, Workload::Load { .. });
    if !climb::is_of(loaded, slot, record) || !(climbs || record.copies == slot.copies) {
        bail!(
            "the run {} had another place in the order of {}, so it is of another version of cc-bench. Give the \
             experiment another id",
            record.run_id,
            loaded.experiment.id
        );
    }
    Ok(())
}

/// Nobody goes on with an experiment that is another one now. That there are more blocks is fine: those that were there
/// stay the same.
fn same_experiment(folder: &Path, now: &Experiment) -> Result<()> {
    let path = folder.join(EXPERIMENT);
    // Raw results go before the record does, and then nobody can tell.
    let Ok(text) = std::fs::read_to_string(&path) else { return Ok(()) };
    let before: Experiment =
        serde_json::from_str(&text).with_context(|| format!("{} is not an experiment", path.display()))?;
    let same = |one: &Experiment| Experiment {
        title: String::new(),
        hypothesis: String::new(),
        owner: String::new(),
        risks: Vec::new(),
        rollback: String::new(),
        schedule: Schedule { blocks: 1, rest_s: 0.0, stop_after_failures: 1, ..one.schedule.clone() },
        ..one.clone()
    };
    if same(&before) != same(now) {
        bail!(
            "{} has changed since the run {}: what was measured is of another experiment. Give the new one another id",
            now.id,
            folder.file_name().unwrap_or_default().to_string_lossy()
        );
    }
    Ok(())
}

/// The tools whose versions matter here: those that tasks use, and those that some arm names. They are the same for all
/// the arms, so that an arm with another shell is not another environment.
fn tools(loaded: &Loaded) -> Vec<&'static str> {
    let words = |arm: &Arm| match &loaded.experiment.workload {
        Workload::Command { command, .. } | Workload::Probe { command, .. } | Workload::Load { command, .. } => {
            fill(command, &arm.vars)
        }
        Workload::Claude { .. } | Workload::Long { .. } => Vec::new(),
    };
    let named: BTreeSet<String> = loaded.arms.iter().flat_map(|one| words(&one.arm)).collect();
    let is_named = |tool: &str| named.iter().any(|word| Path::new(word).file_name().is_some_and(|name| name == tool));
    let tools = TOOLS.iter().enumerate().filter(|(at, tool)| *at < ALWAYS || is_named(tool));
    tools.map(|(_, tool)| *tool).collect()
}

fn rest(time: Duration, stop: &Stop) {
    let until = Instant::now() + time;
    while !stop.asked() {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        std::thread::sleep(left.min(Duration::from_millis(50)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::environment::ClaudeSetup;

    #[test]
    fn what_nobody_said_that_would_change_is_a_problem() {
        let with = |version: &str, configuration: &str| Environment {
            load_1m: Some(version.len() as f64),
            claude: Some(ClaudeSetup {
                version: Some(version.to_owned()),
                configuration: Some(configuration.to_owned()),
                ..ClaudeSetup::default()
            }),
            ..Environment::default()
        };
        let between = ["claude.configuration"];
        let version = ["claude.version".to_owned()];
        let mut seen = Seen::default();
        assert_eq!(seen.differences("a", &with("1", "x"), &[], &between), Vec::<String>::new());
        // Another arm is set up in another way, and that is what it is for.
        assert_eq!(seen.differences("b", &with("1", "y"), &[], &between), Vec::<String>::new());
        // The same arm is not.
        let problems = seen.differences("b", &with("1", "z"), &[], &between);
        assert_eq!(problems, ["claude.configuration is z and was y in the first run of this arm"]);
        let problems = seen.differences("a", &with("2", "x"), &[], &between);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].starts_with("claude.version is 2 and was 1"), "{problems:?}");
        assert_eq!(seen.differences("a", &with("2", "x"), &version, &["claude.version"]), Vec::<String>::new());

        // Two arms with two programs have two versions, and one arm has only one.
        let between = ["claude.configuration", "claude.version"];
        let mut seen = Seen::default();
        assert_eq!(seen.differences("a", &with("1", "x"), &[], &between), Vec::<String>::new());
        assert_eq!(seen.differences("b", &with("2", "y"), &[], &between), Vec::<String>::new());
        assert_eq!(seen.differences("b", &with("3", "y"), &[], &between).len(), 1);
    }

    #[test]
    fn a_run_that_does_not_say_its_cost_is_not_free() {
        let mut purse = Purse { limit: Some(10.0), spent: 0.0, dearest: 0.0, unknown: 0 };
        let mut record = lab_core::run::example("a", 1.0);
        for cost in [1.0, 3.0] {
            record.cost_usd = lab_core::Observed::Known(cost);
            purse.pay(&record);
        }
        assert_eq!(purse.left(), Some(6.0));
        record.cost_usd = lab_core::Observed::unknown("it was stopped");
        purse.pay(&record);
        assert_eq!((purse.left(), purse.spent), (Some(3.0), 4.0));
    }
}
