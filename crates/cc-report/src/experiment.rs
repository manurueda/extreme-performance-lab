//! What an experiment says: each arm, each arm against the baseline, and every single run.

use crate::doc::{Doc, Table};
use crate::levels::{self, AtOnce, End, Requests};
use crate::say;
use anyhow::Result;
use cc_prompt::done::{self, Done};
use jiff::Timestamp;
use lab_core::experiment::{Arm, Decision, Experiment, Metrics, Role};
use lab_core::incident::{self, Incident, Touch};
use lab_core::run::{Dataset, Outcome, RuleWas, RunRecord};
use lab_core::task::Split;
use lab_core::{ExperimentId, Observed, RunId};
use lab_stats::compare::{self, Ended};
use lab_stats::decide::{Holds, Reason};
use lab_stats::interval::shared_confidence;
use lab_stats::{Answer, Bootstrap, Side, TaskKey, Verdict, restricted_mean};
use lab_store::{Store, Which};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// The three kinds of numbers, in the order in which they are shown. Each one gets answers and tables of its own.
pub const DATASETS: [Dataset; 3] = [Dataset::Real, Dataset::Simulated, Dataset::Demo];

/// What an experiment says with the numbers of one dataset.
#[derive(Debug, Clone, Serialize)]
pub struct ExperimentReport {
    /// Which one.
    pub id: ExperimentId,
    /// Where all of these numbers come from.
    pub dataset: Dataset,
    /// What whoever reads the numbers has to know, if they are not real.
    pub warning: Option<&'static str>,
    /// What it is about. Nothing if its file is not in the lab.
    pub title: Option<String>,
    /// What was expected.
    pub hypothesis: Option<String>,
    /// The metric that decides.
    pub metric: String,
    /// Whether more of it is better, if anybody can tell.
    pub more_is_better: Option<bool>,
    /// The arms, the baseline first.
    pub arms: Vec<ArmReport>,
    /// Each of the others against the baseline.
    pub against: Vec<Against>,
    /// Each arm by how many ran at once, if there was more than one number of them.
    pub at_once: Vec<AtOnce>,
    /// Where more at once were not tried, and why.
    pub ends: Vec<End>,
    /// What was wrong with the service, the network or the machine while some of these ran, by arm. Those runs are in the
    /// numbers like the others: whether they should be is for a person.
    pub incidents: Vec<InIncident>,
    /// How far the blind review of each pair of arms has come, if the experiment wants one.
    pub reviews: Vec<done::State>,
    /// Every run, also those that failed and those that are in no number.
    pub results: Vec<RunRow>,
    /// What else has to be known.
    pub notes: Vec<String>,
}

/// The runs of an arm that were in an incident.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InIncident {
    /// What was wrong, and when.
    pub incident: Incident,
    /// The arm.
    pub arm: String,
    /// Those that were in it.
    pub runs: Vec<RunId>,
    /// Those that could have been: they began before it, and nobody knows how long they took.
    pub perhaps: Vec<RunId>,
    /// How many runs the arm has.
    pub of: usize,
}

/// Which runs of each arm were in each incident. Nothing for those where nobody ran.
fn in_incidents(names: &[(String, Option<Role>)], runs: &[RunRecord], incidents: &[Incident]) -> Vec<InIncident> {
    let mut found = Vec::new();
    for incident in incidents {
        for (arm, _) in names {
            let here: Vec<&RunRecord> = runs.iter().filter(|run| run.arm == *arm).collect();
            let that = |touch: Touch| {
                let those = here.iter().filter(|run| incident.touches(run) == Some(touch));
                those.map(|run| run.run_id.clone()).collect::<Vec<_>>()
            };
            let (surely, perhaps) = (that(Touch::Yes), that(Touch::Perhaps));
            if !surely.is_empty() || !perhaps.is_empty() {
                let (incident, arm) = (incident.clone(), arm.clone());
                found.push(InIncident { incident, arm, runs: surely, perhaps, of: here.len() });
            }
        }
    }
    found
}

/// The incidents of the lab. If they cannot be read, that is something that whoever reads the answer has to know.
pub fn incidents(store: &Store, notes: &mut Vec<String>) -> Vec<Incident> {
    incident::read(store.lab()).unwrap_or_else(|problem| {
        notes
            .push(format!("nobody knows whether these ran in an incident, because the list cannot be read: {problem}"));
        Vec::new()
    })
}

/// What one arm did.
#[derive(Debug, Clone, Serialize)]
pub struct ArmReport {
    /// Its name.
    pub name: String,
    /// What it is for. Nothing if the experiment does not say.
    pub role: Option<Role>,
    /// In how many blocks it has a run that counts.
    pub repetitions: usize,
    /// Its runs, how many were accepted, and the metric in those.
    pub side: Side,
    /// The same, task by task.
    pub tasks: Vec<(TaskKey, Side)>,
    /// The restricted mean time to success, with the failures inside. For several tasks, the mean of theirs.
    pub rmst_ms: Observed<f64>,
    /// All the tokens, failures too, for each accepted run.
    pub tokens_per_accepted: Observed<f64>,
    /// Accepted runs for each hour that the runs took.
    pub goodput_per_h: Observed<f64>,
    /// How the runs that count ended, in one word, and how many did.
    pub outcomes: BTreeMap<String, usize>,
    /// The median of other metrics in accepted runs, and in how many of them it is known.
    pub medians: BTreeMap<String, (f64, usize)>,
    /// How often each rule of the experiment was kept, in the runs that count, whether the work was accepted or not.
    pub rules: BTreeMap<String, Kept>,
    /// How short of memory the machine was. Nothing if no run says it.
    pub memory_pressure: Option<Strain>,
    /// How hot the machine was. Nothing if no run says it.
    pub heat: Option<Strain>,
    /// The highest temperature of the processor in any run that counts, in degrees Celsius.
    pub temperature_c: Option<f64>,
}

/// How often a rule was kept.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Kept {
    /// In how many runs it was.
    pub kept: usize,
    /// In how many it was not.
    pub broken: usize,
    /// In how many there was nothing to keep.
    pub does_not_apply: usize,
    /// In how many nobody knows.
    pub unknown: usize,
}

impl Kept {
    fn of(runs: &[&RunRecord]) -> BTreeMap<String, Self> {
        let mut all: BTreeMap<String, Self> = BTreeMap::new();
        for (name, was) in runs.iter().flat_map(|run| &run.rules) {
            let one = all.entry(name.clone()).or_default();
            *match was.value() {
                Some(RuleWas::Kept) => &mut one.kept,
                Some(RuleWas::Broken) => &mut one.broken,
                Some(RuleWas::DoesNotApply) => &mut one.does_not_apply,
                None => &mut one.unknown,
            } += 1;
        }
        all
    }

    /// For people: of the runs where it applied and somebody could look, in how many it was broken. The others, apart.
    fn say(self) -> String {
        let looked = self.kept + self.broken;
        let first = (looked > 0).then(|| format!("{} of {looked}", self.broken));
        let apart = [(self.does_not_apply, "without anything to keep"), (self.unknown, "unknown")];
        let apart = apart.into_iter().filter(|(n, _)| *n > 0).map(|(n, what)| format!("{n} {what}"));
        first.into_iter().chain(apart).collect::<Vec<_>>().join(", ")
    }
}

/// What the machine went through in the runs of an arm that count, failures too: a median would hide the one that ran
/// hot.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Strain {
    /// The worst level of all of them, as in `docs/metrics.md`.
    pub worst: f64,
    /// In how many it was over the normal level.
    pub over: usize,
    /// How many say it.
    pub runs: usize,
    /// The largest share of the time of a run in which it was over the normal level.
    pub share: Option<f64>,
}

impl Strain {
    fn of(runs: &[&RunRecord], worst: &str, share: &str) -> Option<Self> {
        let all = |metric: &str| -> Vec<f64> {
            let values = runs.iter().filter_map(|run| compare::value(run, metric).value().copied());
            values.filter(|value| value.is_finite()).collect()
        };
        let levels = all(worst);
        Some(Self {
            worst: levels.iter().copied().max_by(f64::total_cmp)?,
            over: levels.iter().filter(|level| **level > 0.0).count(),
            runs: levels.len(),
            share: all(share).into_iter().max_by(f64::total_cmp),
        })
    }

    /// For people: the worst, in how many runs, and for how long.
    fn say(self, metric: &str) -> String {
        let worst = say::number(metric, self.worst);
        if self.over == 0 {
            return format!("{worst} in all {}", self.runs);
        }
        let share = self.share.map_or_else(String::new, |share| format!(", up to {} of the time", say::percent(share)));
        format!("{worst}: over normal in {} of {}{share}", self.over, self.runs)
    }
}

/// One arm against the baseline.
#[derive(Debug, Clone, Serialize)]
pub struct Against {
    /// The arm.
    pub arm: String,
    /// In which tasks: those to develop with and those that are kept apart have a verdict each. Nothing if no task says.
    pub split: Option<Split>,
    /// What [`lab_stats::decide()`] says of it.
    pub verdict: Option<Verdict>,
    /// Why there is no verdict, if there is none.
    pub why_not: Option<String>,
}

/// One run, as a row of a table.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunRow {
    /// Which one.
    pub run_id: RunId,
    /// Of which experiment, if it is of one.
    pub experiment: Option<ExperimentId>,
    /// The arm.
    pub arm: String,
    /// The task, and how it ran.
    pub task: String,
    /// Whether that task is to develop with or kept apart, if there was one.
    pub split: Option<Split>,
    /// The block.
    pub block: u32,
    /// Its place in the order in which all of them ran.
    pub order: u32,
    /// When it began.
    pub at: Timestamp,
    /// How it ended, in one word.
    pub outcome: &'static str,
    /// What went wrong, if something did.
    pub why: String,
    /// The time that it had.
    pub horizon_ms: f64,
    /// Whether it is in the statistics.
    pub valid: bool,
    /// Why it cannot be compared with the others, if it cannot.
    pub left_out: Vec<String>,
    /// The checks that said no, by their names.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub said_no: Vec<String>,
    /// The version of Claude Code, if it took part.
    pub claude: Option<String>,
    /// The metrics that a table or a chart may want. What is not known is not here: the report of the run says why.
    pub values: BTreeMap<String, f64>,
    /// Which of those are estimates.
    pub estimated: BTreeSet<String>,
    /// Whether each rule of the experiment was kept, or why nobody knows.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub rules: BTreeMap<String, Observed<RuleWas>>,
}

/// The metrics that are shown for every run, if it has them, apart from the one that decides.
pub const SHOWN: [&str; 40] = [
    "tvc_ms",
    "first_delivery_ms",
    "validation_ms",
    "wall_ms",
    "agents",
    "agents_peak",
    "tps_active",
    "tps_task",
    "tps_peak_1s",
    "ttft_ms_p50",
    "ttft_ms_p95",
    "input_tokens",
    "output_tokens",
    "cache_read_tokens",
    "cache_write_tokens",
    "cache_share",
    "requests",
    "requests_failed",
    "failed_ratio",
    "retries",
    "throttled",
    "cpu_ratio",
    "gpu_ratio",
    "memory_used_bytes",
    "swap_used_bytes",
    "memory_pressure_worst",
    "memory_pressure_ratio",
    "thermal_worst",
    "thermal_ratio",
    "temperature_c",
    "max_rss_bytes",
    "energy_mj",
    "queue_ms",
    "phase_generation_ms",
    "phase_waiting_ms",
    "phase_tools_ms",
    "phase_build_ms",
    "phase_mcp_ms",
    "phase_hooks_ms",
    "cost_usd",
];

/// The parts of the time of a run that have a column of their own, by their metric. All others are the rest.
const PARTS: [(&str, &str); 7] = [
    ("phase_generation_ms", ">generation"),
    ("phase_waiting_ms", ">waiting"),
    ("phase_tools_ms", ">tools"),
    ("phase_build_ms", ">build"),
    ("phase_mcp_ms", ">mcp"),
    ("phase_hooks_ms", ">hooks"),
    ("validation_ms", ">validation"),
];

impl RunRow {
    /// The row of a run, with the metrics of [`SHOWN`] and these.
    pub fn of(run: &RunRecord, more: &[String]) -> Self {
        let mut values = BTreeMap::new();
        let mut estimated = BTreeSet::new();
        for metric in SHOWN.into_iter().chain(more.iter().map(String::as_str)) {
            let value = compare::value(run, metric);
            if let Some(number) = value.value().copied().filter(|number| number.is_finite()) {
                values.insert(metric.to_owned(), number);
                if !value.is_known() {
                    estimated.insert(metric.to_owned());
                }
            }
        }
        Self {
            run_id: run.run_id.clone(),
            experiment: run.experiment.clone(),
            arm: run.arm.clone(),
            task: TaskKey::of(run).to_string(),
            split: run.split,
            block: run.block,
            order: run.order,
            at: run.started.utc,
            outcome: run.outcome.word(),
            why: why(&run.outcome),
            horizon_ms: run.horizon_ms,
            valid: run.valid(),
            left_out: run.problems.clone(),
            said_no: match &run.outcome {
                Outcome::Rejected { failed } => failed.clone(),
                _ => Vec::new(),
            },
            claude: run.environment.claude.as_ref().and_then(|claude| claude.version.clone()),
            values,
            estimated,
            rules: run.rules.clone(),
        }
    }
}

/// What went wrong, in words.
fn why(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Accepted | Outcome::TimedOut => String::new(),
        Outcome::Rejected { failed } => format!("fails {}", failed.join(", ")),
        Outcome::Failed { why } | Outcome::Stopped { why } => why.clone(),
    }
}

/// The experiment with this name: the one of the lab, or the one that comes with `cc-report demo`.
pub fn definition(store: &Store, id: &ExperimentId) -> Result<Option<Experiment>> {
    Ok(store.experiment(id)?.or_else(|| crate::demo::experiment().filter(|demo| demo.id == *id)))
}

/// An experiment as its runs have to be judged.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Judged {
    /// What its file says, with the thresholds and the metric that it had when it ran. Nothing if nobody has it.
    pub experiment: Option<Experiment>,
    /// The reviews of it that were done, if it wants them.
    pub reviews: Vec<Done>,
    /// What whoever reads the answer has to know about that.
    pub notes: Vec<String>,
    /// When something was wrong that no arm has to do with.
    pub incidents: Vec<Incident>,
}

/// What these runs of an experiment are judged by. What would convince us is written before measuring, and a file can be
/// edited when the numbers are there. So the thresholds and the metric are those that the folder of the first run has,
/// and if the file says something else now, that is said.
pub fn judged(store: &Store, id: &ExperimentId, runs: &[RunRecord]) -> Result<Judged> {
    let now = definition(store, id)?;
    let mut notes = Vec::new();
    let incidents = incidents(store, &mut notes);
    let mut then = None;
    let mut runs: Vec<&RunRecord> = runs.iter().collect();
    runs.sort_by_key(|run| run.started.utc);
    // Raw results go before their record does, so the first one can have lost it. `cc-bench` does not go on with other
    // thresholds, so any of them is as good.
    for run in runs {
        match store.as_it_ran(&run.run_id) {
            Ok(None) => {}
            Ok(Some(found)) if found.id != *id => {}
            Ok(Some(found)) => {
                then = Some(found);
                break;
            }
            Err(problem) => {
                notes.push(format!("what the experiment said when it ran cannot be read: {problem}"));
                break;
            }
        }
    }
    let experiment = match (now, then) {
        (Some(mut now), Some(then)) => {
            let changes = changes(&then, &now);
            if !changes.is_empty() {
                notes.push(format!(
                    "the file of the experiment has changed since it ran: {}. What was written before measuring decides",
                    changes.join(", ")
                ));
                now.decision = then.decision;
                now.metrics.primary = then.metrics.primary;
                now.metrics.more_is_better = then.metrics.more_is_better;
            }
            Some(now)
        }
        (None, Some(then)) => {
            notes.push(format!(
                "`{id}` is not in the folder of experiments any more, so this is what it was when it ran"
            ));
            Some(then)
        }
        (now, None) => now,
    };
    let mut reviews = Vec::new();
    if experiment.as_ref().is_some_and(|one| one.decision.review) {
        match done::kept(store.lab(), id) {
            Ok(kept) => reviews = kept,
            Err(problem) => notes.push(format!("the reviews that were done cannot be read: {problem:#}")),
        }
    }
    Ok(Judged { experiment, reviews, notes, incidents })
}

/// What decides and is not the same.
fn changes(then: &Experiment, now: &Experiment) -> Vec<String> {
    let all = |one: &Experiment| {
        let mut all = BTreeMap::new();
        if let Ok(serde_json::Value::Object(decision)) = serde_json::to_value(&one.decision) {
            all.extend(decision.into_iter().map(|(name, value)| (format!("decision.{name}"), value)));
        }
        all.insert("metrics.primary".to_owned(), one.metrics.primary.clone().into());
        all.insert("metrics.more_is_better".to_owned(), one.metrics.more_is_better.into());
        all
    };
    let (then, now) = (all(then), all(now));
    then.iter()
        .filter(|(name, value)| now.get(*name) != Some(value))
        .map(|(name, value)| {
            let now = now.get(name).cloned().unwrap_or_default();
            format!("`{name}` was {value} and is {now}")
        })
        .collect()
}

/// What this experiment says, once for each of these datasets that has runs of it. If none does and the lab has the
/// experiment, one report without any run.
pub fn reports(
    store: &Store,
    id: &ExperimentId,
    datasets: &[Dataset],
    metric: Option<&str>,
    bootstrap: &Bootstrap,
) -> Result<Vec<ExperimentReport>> {
    let mut all = Vec::new();
    for &dataset in datasets {
        let runs = store.runs(&Which::of(dataset).experiment(id.clone()))?;
        if !runs.is_empty() {
            all.push(of_runs(store, id, dataset, runs, metric, bootstrap)?);
        }
    }
    if let (true, Some(&dataset), Some(_)) = (all.is_empty(), datasets.first(), definition(store, id)?) {
        all.push(of_runs(store, id, dataset, Vec::new(), metric, bootstrap)?);
    }
    Ok(all)
}

/// What this experiment says with these runs, which are all of this dataset.
pub fn of_runs(
    store: &Store,
    id: &ExperimentId,
    dataset: Dataset,
    runs: Vec<RunRecord>,
    metric: Option<&str>,
    bootstrap: &Bootstrap,
) -> Result<ExperimentReport> {
    let mut judged = judged(store, id, &runs)?;
    if let (Some(metric), Some(experiment)) = (metric, &mut judged.experiment)
        && experiment.metrics.primary != metric
    {
        let decides = std::mem::replace(&mut experiment.metrics.primary, metric.to_owned());
        experiment.metrics.more_is_better = None;
        judged.notes.push(format!(
            "somebody asked for `{metric}` now, and before measuring it was written that `{decides}` decides: this is \
             not the verdict of the experiment"
        ));
    }
    let requests = levels::requests(store, &runs)?;
    Ok(report(&judged, id, dataset, runs, &requests, metric, bootstrap))
}

/// The metric that decides, when no experiment says which one: the time to verified completion if some run has it, and
/// if not the time by the clock.
fn usual_metric(runs: &[RunRecord]) -> &'static str {
    let has = |metric| runs.iter().any(|run| compare::value(run, metric).value().is_some());
    if !has("tvc_ms") && has("wall_ms") { "wall_ms" } else { "tvc_ms" }
}

/// Works out the report from the runs, which are all of this dataset, and from what [`levels::requests`] says of them.
pub fn report(
    judged: &Judged,
    id: &ExperimentId,
    dataset: Dataset,
    mut runs: Vec<RunRecord>,
    requests: &BTreeMap<RunId, Requests>,
    metric: Option<&str>,
    bootstrap: &Bootstrap,
) -> ExperimentReport {
    let definition = judged.experiment.as_ref();
    let mut notes = judged.notes.clone();
    let decision = definition.map(|one| one.decision.clone()).unwrap_or_default();
    let bootstrap = bootstrap.with_confidence(decision.confidence);
    leave_out_strangers(definition, &mut runs, &mut notes);

    let metric = match (metric, definition) {
        (Some(metric), _) => metric.to_owned(),
        (None, Some(definition)) => definition.metrics.primary.clone(),
        (None, None) => usual_metric(&runs).to_owned(),
    };
    let more_is_better =
        definition.and_then(|one| one.metrics.more_is_better).or_else(|| compare::more_is_better(&metric));

    // The arms as the experiment has them, and then those that only the runs know.
    let mut names: Vec<(String, Option<Role>)> = Vec::new();
    if let Some(definition) = definition {
        match lab_stats::design::arms(definition) {
            Ok(arms) => names.extend(arms.into_iter().map(|one| (one.arm.name, Some(one.arm.role)))),
            Err(problem) => notes.push(format!("the arms of the experiment make no sense: {problem}")),
        }
        names.sort_by_key(|(_, role)| *role != Some(Role::Baseline));
    } else {
        notes.push(format!(
            "`{id}` is not in the folder of experiments: nobody knows which arm is the baseline or what would \
             convince us, so there is no verdict"
        ));
    }
    let known = names.len();
    for run in &runs {
        if !names.iter().any(|(name, _)| *name == run.arm) {
            names.push((run.arm.clone(), None));
        }
    }
    if definition.is_some() && names.len() > known {
        let strangers: Vec<&str> = names[known..].iter().map(|(name, _)| name.as_str()).collect();
        notes.push(format!("the experiment has no arm called {}, and there are runs of it", strangers.join(", ")));
    }

    let horizons = horizons(&runs);
    let secondary: Vec<String> = definition.map(|one| one.metrics.secondary.clone()).unwrap_or_default();
    let of = |name: &str| runs.iter().filter(|run| run.arm == name).collect::<Vec<_>>();
    let arms: Vec<ArmReport> = names
        .iter()
        .map(|(name, role)| arm(name, *role, &of(name), &metric, &secondary, &horizons, &bootstrap))
        .collect();

    let against = definition.map(|one| against(one, &decision, &metric, &names, &runs, &bootstrap, &mut notes));
    let missing: Vec<&str> = arms.iter().filter(|arm| arm.side.runs == 0).map(|arm| arm.name.as_str()).collect();
    if !missing.is_empty() && !runs.is_empty() {
        notes.push(format!("no run that counts of: {}", missing.join(", ")));
    }
    if runs.is_empty() {
        notes.push("nothing has run yet".to_owned());
    }
    notes.extend(definition.into_iter().flat_map(|one| offered(one, &runs)));
    let incidents = in_incidents(&names, &runs, &judged.incidents);
    if !incidents.is_empty() {
        let all: BTreeSet<&RunId> = incidents.iter().flat_map(|one| one.runs.iter().chain(&one.perhaps)).collect();
        let arms = names.iter().filter_map(|(arm, _)| {
            let here: BTreeSet<&RunId> = incidents
                .iter()
                .filter(|one| one.arm == *arm)
                .flat_map(|one| one.runs.iter().chain(&one.perhaps))
                .collect();
            (!here.is_empty()).then(|| format!("{} of {arm}", here.len()))
        });
        notes.push(format!(
            "{} of {} ran, or could have, while something was wrong with the service, the network or the machine ({}). \
             None is left out because of that",
            all.len(),
            say::many(runs.len(), "run"),
            arms.collect::<Vec<_>>().join(", ")
        ));
    }
    if levels::uneven(&runs) {
        notes.push(
            "not all arms went equally far up, so what is said of all the runs of each one is not of the same levels. \
             The verdicts are, and so is each line of the table by how many ran at once"
                .to_owned(),
        );
    }
    let reviews = reviews(definition, &runs, &judged.reviews);
    notes.extend(reviews.iter().map(done::State::say));
    let mut more = secondary;
    more.push(metric.clone());
    ExperimentReport {
        id: id.clone(),
        dataset,
        warning: say::warning(dataset),
        title: definition.map(|one| one.title.clone()),
        hypothesis: definition.map(|one| one.hypothesis.clone()),
        at_once: levels::at_once(&names, &runs, requests, &metric),
        ends: levels::ends(&runs),
        metric,
        more_is_better,
        arms,
        against: against.unwrap_or_default(),
        incidents,
        reviews,
        results: runs.iter().map(|run| RunRow::of(run, &more)).collect(),
        notes,
    }
}

/// Whether what an arm only offers was used at all. If nobody took it, its numbers are not about it.
fn offered(definition: &Experiment, runs: &[RunRecord]) -> Vec<String> {
    let arms = lab_stats::design::arms(definition).unwrap_or_default();
    let look = |arm: &Arm| {
        let here: Vec<_> = runs.iter().filter(|run| run.arm == arm.name && run.valid()).collect();
        if arm.offers.is_empty() || here.is_empty() {
            return None;
        }
        let uses: Vec<f64> = here.iter().filter_map(|run| run.metrics.get("offered_uses")?.value().copied()).collect();
        let used = uses.iter().filter(|times| **times > 0.0).count();
        let (name, what) = (&arm.name, arm.offers.join(", "));
        Some(match (uses.len(), used) {
            (0, _) => format!("nobody knows whether {name} used what it was offered ({what})"),
            (known, 0) => format!(
                "{name} was offered {what}, and none of the {} where that is known used it: what is different in its \
                 numbers is what the offer costs, and says nothing about {what}",
                say::many(known, "run")
            ),
            (known, used) => {
                format!("{name} used what it was offered ({what}) in {used} of {}", say::many(known, "run"))
            }
        })
    };
    arms.iter().filter_map(|one| look(&one.arm)).collect()
}

/// How far the reviews are that an experiment wants. None if it wants none, or if nothing has run.
fn reviews(definition: Option<&Experiment>, runs: &[RunRecord], kept: &[Done]) -> Vec<done::State> {
    let Some(one) = definition.filter(|one| one.decision.review && !runs.is_empty()) else { return Vec::new() };
    // If its arms make no sense, that was said above.
    let pairs = done::wanted(one).unwrap_or_default();
    pairs.iter().map(|arms| done::state(runs, arms, kept, &one.decision)).collect()
}

/// What makes an arm what it is: how Claude Code is set up, or which program it is.
const ARM: [&str; 2] = ["claude.configuration", "program"];

/// Finds runs that were not made in the same place or with the same versions as the others, says so in their
/// `problems`, and so leaves them out. What most of the runs have is what is right.
pub(crate) fn leave_out_strangers(definition: Option<&Experiment>, runs: &mut [RunRecord], notes: &mut Vec<String>) {
    let common = definition.map_or_else(|| ARM.to_vec(), Experiment::may_differ);
    // Inside of one arm with one task nothing is another arm.
    let own: Vec<&str> = definition.iter().flat_map(|one| &one.varies).map(String::as_str).collect();
    let everybody: Vec<usize> = (0..runs.len()).filter(|&at| runs[at].valid()).collect();
    let mut cells = BTreeMap::<(String, TaskKey), Vec<usize>>::new();
    for &at in &everybody {
        cells.entry((runs[at].arm.clone(), TaskKey::of(&runs[at]))).or_default().push(at);
    }
    let mut problems = strangers(runs, &everybody, &common);
    for cell in cells.values() {
        problems.extend(strangers(runs, cell, &own));
    }
    let mut out = BTreeSet::new();
    for (at, problem) in problems {
        out.insert(at);
        if !runs[at].problems.contains(&problem) {
            runs[at].problems.push(problem);
        }
    }
    if !out.is_empty() {
        notes.push(format!(
            "left out, because they were made somewhere else or with other versions than most: {}. If that is what the \
             experiment is about, write it in `varies`",
            say::many(out.len(), "run")
        ));
    }
}

/// Those that differ from what most of these have, and in what.
fn strangers(runs: &[RunRecord], among: &[usize], allowed: &[&str]) -> Vec<(usize, String)> {
    // The same environment as the first one of a group is the same group.
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for &at in among {
        let same =
            |group: &&mut Vec<usize>| runs[group[0]].environment.differences(&runs[at].environment, allowed).is_empty();
        match groups.iter_mut().find(same) {
            Some(group) => group.push(at),
            None => groups.push(vec![at]),
        }
    }
    // Of two that are as large, the newest: `max_by_key` gives the last one.
    let Some(most) = groups.iter().max_by_key(|group| group.len()).map(|group| group[0]) else { return Vec::new() };
    let mut found = Vec::new();
    for group in groups.iter().filter(|group| group[0] != most) {
        let differences = runs[most].environment.differences(&runs[group[0]].environment, allowed);
        for one in differences {
            let words = format!("{} is {}, and in most runs it is {}", one.what, one.other, one.one);
            found.extend(group.iter().map(|&at| (at, words.clone())));
        }
    }
    found
}

/// The shortest time that any run of each task had.
fn horizons(runs: &[RunRecord]) -> BTreeMap<TaskKey, f64> {
    let mut all = BTreeMap::new();
    for run in runs.iter().filter(|run| run.valid()) {
        let horizon = all.entry(TaskKey::of(run)).or_insert(run.horizon_ms);
        *horizon = run.horizon_ms.min(*horizon);
    }
    all
}

fn arm(
    name: &str,
    role: Option<Role>,
    runs: &[&RunRecord],
    metric: &str,
    secondary: &[String],
    horizons: &BTreeMap<TaskKey, f64>,
    bootstrap: &Bootstrap,
) -> ArmReport {
    // What is asked of each run is its time. The mean with the failures inside is of the whole arm.
    let of_a_run = if metric == "rmst_ms" { "tvc_ms" } else { metric };
    let valid: Vec<&RunRecord> = runs.iter().copied().filter(|run| run.valid()).collect();
    let accepted: Vec<&RunRecord> = valid.iter().copied().filter(|run| run.outcome.accepted()).collect();
    let keys: BTreeSet<TaskKey> = runs.iter().map(|run| TaskKey::of(run)).collect();
    let mut outcomes = BTreeMap::new();
    for run in &valid {
        *outcomes.entry(run.outcome.word().to_owned()).or_insert(0) += 1;
    }
    let mut medians = BTreeMap::new();
    for metric in SHOWN.into_iter().chain(secondary.iter().map(String::as_str)) {
        let values: Vec<f64> = accepted.iter().filter_map(|run| compare::value(run, metric).value().copied()).collect();
        if let Some(median) = lab_stats::median(&values) {
            medians.insert(metric.to_owned(), (median, values.len()));
        }
    }
    ArmReport {
        name: name.to_owned(),
        role,
        repetitions: valid.iter().map(|run| run.block).collect::<BTreeSet<_>>().len(),
        side: Side::of(runs.iter().copied(), of_a_run, bootstrap),
        tasks: keys
            .into_iter()
            .map(|key| {
                let of_task = runs.iter().copied().filter(|run| TaskKey::of(run) == key);
                let side = Side::of(of_task, of_a_run, bootstrap);
                (key, side)
            })
            .collect(),
        rmst_ms: rmst(&valid, horizons),
        tokens_per_accepted: tokens_per_accepted(&valid),
        goodput_per_h: goodput(&valid),
        outcomes,
        medians,
        rules: Kept::of(&valid),
        memory_pressure: Strain::of(&valid, "memory_pressure_worst", "memory_pressure_ratio"),
        heat: Strain::of(&valid, "thermal_worst", "thermal_ratio"),
        temperature_c: valid
            .iter()
            .filter_map(|run| compare::value(run, "temperature_c").value().copied())
            .filter(|value| value.is_finite())
            .max_by(f64::total_cmp),
    }
}

fn rmst(valid: &[&RunRecord], horizons: &BTreeMap<TaskKey, f64>) -> Observed<f64> {
    if !valid.iter().any(|run| run.tvc_ms.is_some()) {
        return Observed::unknown("no run says when its work was right");
    }
    let mut tries = BTreeMap::<TaskKey, Vec<Ended>>::new();
    for run in valid {
        tries.entry(TaskKey::of(run)).or_default().push(Ended::of(run));
    }
    let means: Option<Vec<f64>> =
        tries.iter().map(|(key, tries)| restricted_mean(tries, *horizons.get(key)?)).collect();
    let mean = means.filter(|means| !means.is_empty()).map(|means| lab_stats::describe::mean(&means));
    Observed::from_option(mean, "nobody waited until the end in some task")
}

fn tokens_per_accepted(valid: &[&RunRecord]) -> Observed<f64> {
    let silent = valid.iter().filter(|run| run.usage.value().is_none()).count();
    if silent > 0 {
        return Observed::unknown(format!("{silent} of {} runs do not say how many tokens they used", valid.len()));
    }
    let accepted = valid.iter().filter(|run| run.outcome.accepted()).count();
    if accepted == 0 {
        return Observed::unknown("no run was accepted");
    }
    let all: u64 = valid.iter().filter_map(|run| run.usage.value()).map(|usage| usage.all_input() + usage.output).sum();
    let each = all as f64 / accepted as f64;
    if valid.iter().all(|run| run.usage.is_known()) {
        Observed::Known(each)
    } else {
        Observed::estimated(each, "some of the counts are estimates")
    }
}

/// Accepted runs for each hour of those that the runs took. The time of a run that failed is in no record, so there it
/// is what we know of it, or all that it had.
pub(crate) fn goodput(valid: &[&RunRecord]) -> Observed<f64> {
    if valid.is_empty() {
        return Observed::unknown("no run counts");
    }
    let took = |run: &&RunRecord| {
        let known = match run.outcome {
            Outcome::Accepted => run.tvc_ms.or_else(|| compare::value(run, "wall_ms").value().copied()),
            // If it went back, it went on after that, and nobody wrote for how long.
            Outcome::Rejected { .. } if compare::value(run, "sent_back").value().is_none_or(|times| *times <= 0.0) => {
                run.first_delivery_ms.map(|first| first + run.validation_ms.unwrap_or(0.0))
            }
            _ => None,
        };
        known.unwrap_or(run.horizon_ms) / f64::from(run.copies.max(1))
    };
    let hours: f64 = valid.iter().map(took).sum::<f64>() / 3_600_000.0;
    let accepted = valid.iter().filter(|run| run.outcome.accepted()).count();
    if hours > 0.0 {
        Observed::estimated(
            accepted as f64 / hours,
            "over the time of the runs, without the rests between them. A failure whose time nobody wrote took all \
             that it had",
        )
    } else {
        Observed::unknown("the runs took no time")
    }
}

fn against(
    definition: &Experiment,
    decision: &Decision,
    metric: &str,
    names: &[(String, Option<Role>)],
    runs: &[RunRecord],
    bootstrap: &Bootstrap,
    notes: &mut Vec<String>,
) -> Vec<Against> {
    let Some((baseline, _)) = names.iter().find(|(_, role)| *role == Some(Role::Baseline)) else {
        notes.push("no arm is the baseline, so there is no verdict".to_owned());
        return Vec::new();
    };
    let others = names
        .iter()
        .filter(|(name, role)| role.is_some() && name != baseline && runs.iter().any(|run| run.arm == *name))
        .map(|(name, _)| name);
    let candidates = candidates(definition);
    if candidates > 1 {
        notes.push(format!(
            "there are {candidates} candidates, so each interval is at {:.2}% for all of them together to be at {}",
            shared_confidence(decision.confidence, candidates) * 100.0,
            say::percent(decision.confidence)
        ));
    }
    let metrics = Metrics { primary: metric.to_owned(), ..definition.metrics.clone() };
    let of = |name: &str| runs.iter().filter(|run| run.arm == name).collect::<Vec<_>>();
    others
        .flat_map(|name| {
            let found = verdicts(&of(baseline), &of(name), &metrics, decision, candidates, bootstrap);
            found.into_iter().map(|(split, found)| match found {
                Ok(verdict) => Against { arm: name.clone(), split, verdict: Some(verdict), why_not: None },
                Err(problem) => Against { arm: name.clone(), split, verdict: None, why_not: Some(problem.to_string()) },
            })
        })
        .collect()
}

/// How many arms somebody proposes. Those that nobody ran yet count too: whoever wrote them down is trying them.
pub fn candidates(experiment: &Experiment) -> usize {
    let arms = lab_stats::design::arms(experiment).unwrap_or_default();
    arms.iter().filter(|one| one.arm.role == Role::Candidate).count()
}

/// What to do with a candidate, for the tasks to develop with and for those that are kept apart. Whoever tries many and
/// keeps the best one finds something by chance, so with several candidates each one has to be surer. `cc-lab` does the
/// same, so both give one answer.
pub fn verdicts(
    baseline: &[&RunRecord],
    candidate: &[&RunRecord],
    metrics: &Metrics,
    decision: &Decision,
    candidates: usize,
    bootstrap: &Bootstrap,
) -> Vec<(Option<Split>, Result<Verdict, lab_stats::Error>)> {
    let confidence = shared_confidence(decision.confidence, candidates);
    let decision = Decision { confidence, ..decision.clone() };
    let splits: BTreeSet<Option<Split>> = baseline.iter().chain(candidate).map(|run| run.split).collect();
    splits
        .into_iter()
        .map(|split| {
            let of = |runs: &[&RunRecord]| -> Vec<RunRecord> {
                runs.iter().filter(|run| run.split == split).map(|run| (*run).clone()).collect()
            };
            let (baseline, candidate) = (of(baseline), of(candidate));
            let all = [baseline.iter().collect(), candidate.iter().collect()];
            let ([baseline, candidate], alone) = levels::both_tried(all);
            let mut found = lab_stats::decide(baseline, candidate, metrics, &decision, bootstrap);
            if let (Ok(found), 1..) = (&mut found, alone) {
                found.notes.push(format!(
                    "only one of the two went that far up in its block, so nothing is compared of {}",
                    say::many(alone, "run")
                ));
            }
            (split, found)
        })
        .collect()
}

/// The tasks of a verdict, for the end of a name.
pub fn split(split: Option<Split>) -> &'static str {
    match split {
        Some(Split::Development) => ", in the tasks to develop with",
        Some(Split::Reserved) => ", in the tasks kept apart",
        None => "",
    }
}

impl ExperimentReport {
    /// Whether some arm has everything that was asked, in each group of tasks.
    pub fn adopts(&self) -> bool {
        self.arms.iter().any(|arm| self.answer(&arm.name) == Some(Answer::Adopt))
    }

    /// The verdict to show of an arm if there is room for one: of the tasks that were kept apart, if there is one.
    pub fn verdict_of(&self, arm: &str) -> Option<&Verdict> {
        self.against.iter().filter(|one| one.arm == arm).max_by_key(|one| one.split)?.verdict.as_ref()
    }

    /// What to do with an arm. What does not hold in one group of tasks does not hold.
    pub fn answer(&self, arm: &str) -> Option<Answer> {
        let answers: Vec<Answer> = self
            .against
            .iter()
            .filter(|one| one.arm == arm)
            .map(|one| one.verdict.as_ref().map_or(Answer::NotEnough, |verdict| verdict.answer))
            .collect();
        [Answer::Reject, Answer::NotEnough, Answer::Adopt].into_iter().find(|answer| answers.contains(answer))
    }

    /// For people.
    pub fn doc(&self) -> Doc {
        let mut doc = Doc::new();
        let title = self.title.as_ref().map_or_else(|| self.id.to_string(), |title| format!("{}: {title}", self.id));
        doc.title(say::heading(self.dataset, &title));
        if let Some(warning) = self.warning {
            doc.warning(warning);
        }
        if let Some(hypothesis) = &self.hypothesis {
            doc.text(format!("Expected: {hypothesis}"));
        }
        for one in &self.against {
            self.verdict(&mut doc, one);
        }
        doc.list(self.notes.clone());
        doc.table(&self.heading(&format!("Arms, by {}", self.metric)), self.arms_table());
        doc.table(&self.heading("How spread they are, and what they cost"), self.spread_table());
        doc.table(&self.heading(&format!("Each task, by {}", self.metric)), self.tasks_table());
        doc.table(&self.heading("Where the time of accepted runs went, in the mean"), self.parts_table());
        for one in &self.against {
            if let Some(verdict) = &one.verdict {
                let name = self.heading(&format!("{} against the baseline{}, task by task", one.arm, split(one.split)));
                doc.table(&name, comparison_table(&verdict.comparison));
            }
        }
        let said_no = "Checks that said no, and in how many of the runs that were checked";
        doc.table(&self.heading(said_no), self.checks_table());
        doc.table(&self.heading("How the machine was"), self.machine_table());
        doc.table(&self.heading("By how many ran at once"), levels::table(&self.at_once, &self.metric));
        doc.table(&self.heading("Where more at once were not tried"), levels::ends_table(&self.ends));
        doc.table(&self.heading("Other metrics: medians of accepted runs"), self.medians_table());
        doc.table(&self.heading("Rules: in how many runs each was broken, accepted or not"), self.rules_table());
        doc.table(&self.heading("Runs in an incident"), self.incidents_table());
        doc.table(&self.heading("Every run"), self.results_table());
        doc
    }

    fn heading(&self, text: &str) -> String {
        say::heading(self.dataset, text)
    }

    fn verdict(&self, doc: &mut Doc, one: &Against) {
        let Some(verdict) = &one.verdict else {
            let why = one.why_not.as_deref().unwrap_or(say::UNKNOWN);
            doc.section(self.heading(&format!("{}{}: no verdict", one.arm, split(one.split)))).text(why);
            return;
        };
        doc.section(self.heading(&format!("{}{}: {}", one.arm, split(one.split), answer(verdict.answer))));
        let reasons = verdict.reasons.iter().map(reason);
        doc.list(reasons.chain(verdict.notes.iter().cloned()).collect());
    }

    fn arms_table(&self) -> Table {
        let mut table =
            Table::new(&["arm", "role", ">accepted", "success", ">repetitions", "median", ">p95", ">p99", ">left out"]);
        for arm in &self.arms {
            let side = &arm.side;
            table.row(vec![
                arm.name.clone(),
                role(arm.role).to_owned(),
                format!("{} of {}", side.accepted, side.runs),
                say::interval(side.success.as_ref(), say::percent),
                arm.repetitions.to_string(),
                self.median(side),
                side.summary.as_ref().map_or_else(|| say::UNKNOWN.to_owned(), |one| self.far(&one.p95, one.n, 20)),
                side.summary.as_ref().map_or_else(|| say::UNKNOWN.to_owned(), |one| self.far(&one.p99, one.n, 100)),
                (side.invalid + side.stopped).to_string(),
            ]);
        }
        table
    }

    /// The median with its interval, or alone if there are too few runs for one.
    fn median(&self, side: &Side) -> String {
        match (&side.median, &side.summary) {
            (Some(median), _) => say::interval(Some(median), |value| say::number(&self.metric, value)),
            (None, Some(summary)) => {
                format!("{} [too few for an interval]", say::number(&self.metric, summary.median))
            }
            (None, None) => say::UNKNOWN.to_owned(),
        }
    }

    /// A percentile, or how many runs there are of those that it needs.
    fn far(&self, percentile: &Observed<f64>, n: usize, needs: usize) -> String {
        match percentile {
            Observed::Unknown(_) => format!("{n} of {needs} runs"),
            known => say::observed(&self.metric, known),
        }
    }

    fn spread_table(&self) -> Table {
        let mut table = Table::new(&[
            "arm",
            ">min",
            ">max",
            ">IQR",
            ">MAD",
            ">mean, failures inside",
            ">cost/accepted",
            ">tokens/accepted",
            ">accepted/hour",
            "outcomes",
        ]);
        for arm in self.arms.iter().filter(|arm| arm.side.runs > 0) {
            let of = |pick: fn(&lab_stats::Summary) -> f64| {
                let summary = arm.side.summary.as_ref();
                summary.map_or_else(|| say::UNKNOWN.to_owned(), |one| say::number(&self.metric, pick(one)))
            };
            let outcomes: Vec<String> = arm.outcomes.iter().map(|(word, n)| format!("{n} {word}")).collect();
            table.row(vec![
                arm.name.clone(),
                of(|one| one.min),
                of(|one| one.max),
                of(|one| one.iqr),
                of(|one| one.mad),
                say::observed("rmst_ms", &arm.rmst_ms),
                say::observed("cost_usd", &arm.side.cost_per_accepted_usd),
                say::observed("tokens", &arm.tokens_per_accepted),
                say::observed("goodput_per_h", &arm.goodput_per_h),
                outcomes.join(", "),
            ]);
        }
        table
    }

    /// Each task in each arm that ran it. The arms of one task are next to each other.
    fn by_task(&self) -> Vec<(&TaskKey, &ArmReport, &Side)> {
        let mut all = Vec::new();
        for arm in &self.arms {
            all.extend(arm.tasks.iter().map(|(key, side)| (key, arm, side)));
        }
        all.sort_by_key(|(key, ..)| *key);
        all
    }

    /// The runs that count of a task in an arm, and that were accepted.
    fn accepted_of(&self, arm: &ArmReport, key: &TaskKey) -> Vec<&RunRow> {
        let (arm, task) = (&arm.name, key.to_string());
        let these = |run: &&RunRow| run.valid && run.outcome == "accepted" && run.arm == *arm && run.task == task;
        self.results.iter().filter(these).collect()
    }

    /// Each task by itself. Nothing if there is only one: a median of several is the one of none of them.
    fn tasks_table(&self) -> Table {
        let mut table = Table::new(&[
            "task",
            "arm",
            ">accepted",
            "median",
            ">min",
            ">max",
            ">cost/accepted",
            ">tokens written, median",
        ]);
        if self.arms.iter().all(|arm| arm.tasks.len() < 2) {
            return table;
        }
        for (key, arm, side) in self.by_task() {
            let of = |pick: fn(&lab_stats::Summary) -> f64| {
                let summary = side.summary.as_ref();
                summary.map_or_else(|| say::UNKNOWN.to_owned(), |one| say::number(&self.metric, pick(one)))
            };
            let runs = self.accepted_of(arm, key);
            let written: Vec<f64> = runs.iter().filter_map(|run| run.values.get("output_tokens").copied()).collect();
            let written = lab_stats::median(&written);
            table.row(vec![
                key.to_string(),
                arm.name.clone(),
                format!("{} of {}", side.accepted, side.runs),
                self.median(side),
                of(|one| one.min),
                of(|one| one.max),
                say::observed("cost_usd", &side.cost_per_accepted_usd),
                written.map_or_else(|| say::UNKNOWN.to_owned(), |tokens| say::number("output_tokens", tokens)),
            ]);
        }
        table
    }

    /// What each phase is of the time of a run. Nothing if nobody looked at the phases.
    fn parts_table(&self) -> Table {
        let shares = |run: &RunRow| {
            let whole = run.values.get("tvc_ms").copied().filter(|whole| *whole > 0.0)?;
            run.values.get(PARTS[0].0)?;
            Some(PARTS.map(|(metric, _)| run.values.get(metric).map_or(0.0, |part| part / whole)))
        };
        let mut rows = Vec::new();
        for (key, arm, _) in self.by_task() {
            let runs: Vec<_> = self.accepted_of(arm, key).into_iter().filter_map(shares).collect();
            if !runs.is_empty() {
                let mean = |part| runs.iter().map(|run| run[part]).sum::<f64>() / runs.len() as f64;
                rows.push((key, arm, std::array::from_fn::<f64, { PARTS.len() }, _>(mean)));
            }
        }
        // What no run had gets no column.
        let there: Vec<usize> =
            (0..PARTS.len()).filter(|&part| rows.iter().any(|(.., means)| means[part] > 0.0)).collect();
        let names = there.iter().map(|&part| PARTS[part].1);
        let mut table = Table::new(&["task", "arm"].into_iter().chain(names).chain([">the rest"]).collect::<Vec<_>>());
        for (key, arm, means) in rows {
            let rest = (1.0 - means.iter().sum::<f64>()).max(0.0);
            let cells = there.iter().map(|&part| means[part]).chain([rest]).map(say::percent);
            table.row([key.to_string(), arm.name.clone()].into_iter().chain(cells).collect());
        }
        table
    }

    /// It tells work that was nearly right from work that was all wrong, such as one question of seven. Nothing if every
    /// check passed.
    fn checks_table(&self) -> Table {
        let of = |arm: &ArmReport| {
            let is_checked = |run: &&RunRow| run.valid && ["accepted", "rejected"].contains(&run.outcome);
            self.results.iter().filter(|run| run.arm == arm.name).filter(is_checked).collect::<Vec<_>>()
        };
        let arms: Vec<(String, Vec<&RunRow>)> =
            self.arms.iter().map(|arm| (format!(">{}", arm.name), of(arm))).collect();
        let names = arms.iter().map(|(name, _)| name.as_str());
        let mut table = Table::new(&["task", "check"].into_iter().chain(names).collect::<Vec<_>>());
        // With many arms this would be too wide for anybody.
        if arms.len() > 8 {
            return table;
        }
        let all = arms.iter().flat_map(|(_, runs)| runs);
        let which: BTreeSet<_> = all.flat_map(|run| run.said_no.iter().map(|check| (&run.task, check))).collect();
        for (task, check) in which {
            let cell = |(_, runs): &(String, Vec<&RunRow>)| {
                let here: Vec<_> = runs.iter().filter(|run| run.task == *task).collect();
                format!("{} of {}", here.iter().filter(|run| run.said_no.contains(check)).count(), here.len())
            };
            table.row([task.clone(), check.clone()].into_iter().chain(arms.iter().map(cell)).collect());
        }
        table
    }

    /// What the machine had to do for each arm. Nothing if nobody measured it.
    fn machine_table(&self) -> Table {
        let mut table = Table::new(&[
            "arm",
            ">processors, median",
            ">memory, median of the most",
            ">swap, median of the most",
            "memory pressure, the worst",
            "heat, the worst",
            ">temperature, the most",
        ]);
        let usual = ["cpu_ratio", "memory_used_bytes", "swap_used_bytes"];
        let measured = |arm: &ArmReport| {
            usual.iter().any(|metric| arm.medians.contains_key(*metric))
                || arm.memory_pressure.is_some()
                || arm.heat.is_some()
                || arm.temperature_c.is_some()
        };
        if !self.arms.iter().any(measured) {
            return table;
        }
        let unknown = || say::UNKNOWN.to_owned();
        for arm in self.arms.iter().filter(|arm| arm.side.runs > 0) {
            let mut cells = vec![arm.name.clone()];
            cells.extend(
                usual.map(|metric| {
                    arm.medians.get(metric).map_or_else(unknown, |(value, _)| say::number(metric, *value))
                }),
            );
            cells.push(arm.memory_pressure.map_or_else(unknown, |one| one.say("memory_pressure_worst")));
            cells.push(arm.heat.map_or_else(unknown, |one| one.say("thermal_worst")));
            cells.push(arm.temperature_c.map_or_else(unknown, |value| say::number("temperature_c", value)));
            table.row(cells);
        }
        table
    }

    fn medians_table(&self) -> Table {
        let arms: Vec<&ArmReport> = self.arms.iter().filter(|arm| arm.side.accepted > 0).collect();
        let names: Vec<String> = arms.iter().map(|arm| format!(">{}", arm.name)).collect();
        let columns: Vec<&str> = std::iter::once("metric").chain(names.iter().map(String::as_str)).collect();
        let mut table = Table::new(&columns);
        // With many arms this would be too wide for anybody.
        if arms.len() > 8 {
            return table;
        }
        let metrics: BTreeSet<&String> = arms.iter().flat_map(|arm| arm.medians.keys()).collect();
        for metric in metrics.into_iter().filter(|metric| **metric != self.metric) {
            let cell = |arm: &&ArmReport| match arm.medians.get(metric) {
                Some((value, n)) if *n == arm.side.accepted => say::number(metric, *value),
                Some((value, n)) => format!("{} (in {n} of {})", say::number(metric, *value), arm.side.accepted),
                None => say::UNKNOWN.to_owned(),
            };
            table.row(std::iter::once(metric.clone()).chain(arms.iter().map(cell)).collect());
        }
        table
    }

    /// By arm in the rows, because an experiment can have many arms and has few rules.
    fn rules_table(&self) -> Table {
        let mut table = Table::new(&["rule", "arm", ">broken"]);
        let names: BTreeSet<&String> = self.arms.iter().flat_map(|arm| arm.rules.keys()).collect();
        for name in names {
            for (arm, kept) in self.arms.iter().filter_map(|arm| Some((arm, arm.rules.get(name)?))) {
                table.row(vec![name.clone(), arm.name.clone(), kept.say()]);
            }
        }
        table
    }

    fn incidents_table(&self) -> Table {
        let mut table = Table::new(&["arm", ">in it", ">perhaps", "what was wrong", "from", "to", "which runs"]);
        for one in &self.incidents {
            let surely = one.runs.iter().map(ToString::to_string);
            let perhaps = one.perhaps.iter().map(|run| format!("{run} (perhaps)"));
            table.row(vec![
                one.arm.clone(),
                format!("{} of {}", one.runs.len(), one.of),
                one.perhaps.len().to_string(),
                format!("{}: {}", one.incident.about.word(), one.incident.what),
                one.incident.from.to_string(),
                one.incident.to.to_string(),
                surely.chain(perhaps).collect::<Vec<_>>().join(", "),
            ]);
        }
        table
    }

    fn results_table(&self) -> Table {
        let mut table = Table::new(&[">block", ">order", "arm", "task", "outcome", ">value", "run", "what happened"]);
        for run in &self.results {
            let value = run.values.get(&self.metric).map_or_else(
                || say::UNKNOWN.to_owned(),
                |value| {
                    let mark = if run.estimated.contains(&self.metric) { "~" } else { "" };
                    format!("{mark}{}", say::number(&self.metric, *value))
                },
            );
            let out = run.left_out.iter().map(|why| format!("left out: {why}"));
            let what: Vec<String> =
                Some(run.why.clone()).filter(|why| !why.is_empty()).into_iter().chain(out).collect();
            table.row(vec![
                run.block.to_string(),
                run.order.to_string(),
                run.arm.clone(),
                run.task.clone(),
                run.outcome.to_owned(),
                value,
                run.run_id.to_string(),
                what.join("; "),
            ]);
        }
        table
    }
}

/// What to do, in words.
pub fn answer(answer: Answer) -> &'static str {
    match answer {
        Answer::Adopt => "adopt, if a person approves it",
        Answer::Reject => "reject",
        Answer::NotEnough => "not enough to tell",
    }
}

/// One of the things that were asked, and whether it holds.
pub fn reason(reason: &Reason) -> String {
    let holds = match reason.holds {
        Holds::Yes => "yes",
        Holds::No => "NO",
        Holds::Unsure => "not sure",
    };
    format!("{holds}: {}", reason.why)
}

/// What an arm is for, in one word.
pub fn role(role: Option<Role>) -> &'static str {
    match role {
        Some(Role::Baseline) => "baseline",
        Some(Role::Current) => "current",
        Some(Role::Candidate) => "candidate",
        None => "",
    }
}

/// Two arms, task by task, and all the tasks together in the last row.
pub fn comparison_table(found: &lab_stats::Comparison) -> Table {
    let mut table = Table::new(&[
        "task",
        ">accepted, baseline",
        ">accepted, candidate",
        ">median, baseline",
        ">median, candidate",
        "times better",
        "with the failures inside",
    ]);
    let accepted = |side: &Side| format!("{} of {}", side.accepted, side.runs);
    let median = |side: &Side| {
        side.summary.as_ref().map_or_else(|| say::UNKNOWN.to_owned(), |one| say::number(&found.metric, one.median))
    };
    let restricted = |one: Option<&lab_stats::Restricted>| match one {
        Some(one) => say::interval(one.speedup.as_ref(), say::times),
        None => String::new(),
    };
    for task in &found.tasks {
        table.row(vec![
            task.key.to_string(),
            accepted(&task.baseline),
            accepted(&task.candidate),
            median(&task.baseline),
            median(&task.candidate),
            say::interval(task.speedup.as_ref(), say::times),
            restricted(task.restricted.as_ref()),
        ]);
    }
    table.row(vec![
        "all, geometric mean".to_owned(),
        accepted(&found.baseline),
        accepted(&found.candidate),
        String::new(),
        String::new(),
        say::interval(found.speedup.as_ref(), say::times),
        restricted(found.restricted.as_ref()),
    ]);
    table
}

/// Whether an experiment is for the simulated provider, as far as its file says.
pub fn simulates(experiment: &Experiment) -> bool {
    let arms = || experiment.arms.iter().chain(experiment.factors.iter().flat_map(|factor| &factor.levels));
    experiment.workload.simulate().is_some()
        || experiment.workload.claude().is_some_and(|claude| claude.simulate.is_some())
        || arms().any(|arm| arm.claude.simulate.is_some())
}
