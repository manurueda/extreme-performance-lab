//! How a metric went over time: what got worse when a version changed, and what nobody has measured since.
//!
//! The same arm of the same experiment, with the same tasks, is measured again and again. Each time that Claude Code,
//! the system, the model or a tool has another version, what was measured with it is compared with what was measured
//! before, task by task, by the same arithmetic as an experiment. What is told apart from noise is what is said.

use crate::doc::{Doc, Table};
use crate::say;
use anyhow::{Result, bail};
use jiff::Timestamp;
use lab_core::ExperimentId;
use lab_core::environment::Difference;
use lab_core::run::{Dataset, RunRecord};
use lab_stats::decide::FEWEST_BLOCKS;
use lab_stats::interval::shared_confidence;
use lab_stats::{Bootstrap, Interval, Side, compare, newcombe};
use lab_store::{Store, Which};
use serde::Serialize;
use std::collections::BTreeMap;

/// What to look at.
#[derive(Debug, Clone)]
pub struct Question {
    /// Where the numbers come from.
    pub dataset: Dataset,
    /// The metric.
    pub metric: String,
    /// Whose versions: names as in [`lab_core::environment::Environment::differences`], such as `claude.version`, `os`
    /// or `tools`.
    pub by: Vec<String>,
    /// Only of this experiment.
    pub experiment: Option<ExperimentId>,
    /// Only since this moment.
    pub since: Option<Timestamp>,
    /// Versions that are there now, and that nobody may have measured with yet.
    pub now: BTreeMap<String, String>,
    /// How much worse something has to be, as a part of what it was, for us to say it.
    pub margin: f64,
}

/// What changes behind our backs: Claude Code, the system, the model and the tools.
pub const USUAL: [&str; 4] = ["claude.version", "os", "claude.model", "tools"];

/// How a metric went over time.
#[derive(Debug, Clone, Serialize)]
pub struct Regressions {
    /// Where the numbers come from.
    pub dataset: Dataset,
    /// The metric.
    pub metric: String,
    /// Each arm of each experiment, with what was measured after each change.
    pub histories: Vec<History>,
    /// What nobody has measured since something changed.
    pub stale: Vec<Stale>,
    /// How many comparisons there are, and how sure each one has to be for all of them to be as sure as was asked.
    pub comparisons: usize,
    /// That confidence.
    pub confidence: f64,
    /// Runs that are in no number.
    pub left_out: usize,
    /// What else has to be known.
    pub notes: Vec<String>,
}

/// The same arm of the same experiment, over time.
#[derive(Debug, Clone, Serialize)]
pub struct History {
    /// Of which experiment, if it is of one.
    pub experiment: Option<ExperimentId>,
    /// The arm.
    pub arm: String,
    /// What was measured with the same versions, from the oldest to the newest.
    pub eras: Vec<Era>,
}

/// What was measured with the same versions.
#[derive(Debug, Clone, Serialize)]
pub struct Era {
    /// The versions.
    pub versions: BTreeMap<String, String>,
    /// When it was first measured with them.
    pub from: Timestamp,
    /// When it was last measured with them.
    pub to: Timestamp,
    /// The runs, and the metric in those that were accepted.
    pub side: Side,
    /// What changed since the one before. Nothing in the first one.
    pub change: Option<Change>,
}

/// What changed, and what it did.
#[derive(Debug, Clone, Serialize)]
pub struct Change {
    /// Which versions, from which and to which.
    pub versions: Vec<Difference>,
    /// How many times better it is than before. Over 1 it is better, whatever the metric.
    pub speedup: Option<Interval>,
    /// The rate of accepted work, minus the one before.
    pub quality: Option<Interval>,
    /// What that means.
    pub verdict: Moved,
    /// Why, in words.
    pub why: String,
}

/// What a change did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Moved {
    /// It surely got worse.
    Worse,
    /// It surely got better.
    Better,
    /// If something changed, it is smaller than the noise.
    CannotTell,
    /// There are too few runs to say anything.
    TooFew,
}

/// An arm that nobody has measured with the version that there is now.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Stale {
    /// Of which experiment.
    pub experiment: Option<ExperimentId>,
    /// The arm.
    pub arm: String,
    /// What changed since: with what it was last measured, and what there is now.
    pub changed: Vec<Difference>,
    /// When it was last measured.
    pub measured: Timestamp,
}

/// The versions of a run that somebody asked for.
fn versions(run: &RunRecord, by: &[String]) -> BTreeMap<String, String> {
    let nothing = lab_core::environment::Environment::default();
    let covers =
        |name: &str, what: &str| what.strip_prefix(name).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
    // What an empty environment does not have is what this one says.
    let said = nothing.differences(&run.environment, &[]);
    said.into_iter()
        .filter(|one| by.iter().any(|name| covers(name, &one.what)))
        .map(|one| (one.what, one.other))
        .collect()
}

fn differences(one: &BTreeMap<String, String>, other: &BTreeMap<String, String>) -> Vec<Difference> {
    let names: std::collections::BTreeSet<_> = one.keys().chain(other.keys()).collect();
    let say = |value: Option<&String>| value.cloned().unwrap_or_else(|| say::UNKNOWN.to_owned());
    names
        .into_iter()
        .filter(|what| one.get(*what) != other.get(*what))
        .map(|what| Difference { what: what.clone(), one: say(one.get(what)), other: say(other.get(what)) })
        .collect()
}

/// Looks at the runs of the lab.
pub fn regressions(store: &Store, question: &Question, bootstrap: &Bootstrap) -> Result<Regressions> {
    let mut which = Which::of(question.dataset);
    if let Some(id) = &question.experiment {
        which = which.experiment(id.clone());
    }
    if let Some(since) = question.since {
        which = which.since(since);
    }
    of_runs(store.runs(&which)?, question, bootstrap)
}

/// The runs of one era.
struct Group {
    versions: BTreeMap<String, String>,
    runs: Vec<RunRecord>,
}

/// Looks at these runs, which are from the oldest to the newest and all of the dataset of the question.
pub fn of_runs(runs: Vec<RunRecord>, question: &Question, bootstrap: &Bootstrap) -> Result<Regressions> {
    let metric = question.metric.as_str();
    if compare::more_is_better(metric).is_none() {
        bail!(lab_stats::Error::Direction(metric.to_owned()));
    }
    if question.by.is_empty() {
        bail!("say whose versions to look at, such as claude.version");
    }
    if !(0.0..1.0).contains(&question.margin) {
        bail!("the margin goes from 0 to 1");
    }
    let all = runs.len();
    let runs: Vec<RunRecord> = runs.into_iter().filter(RunRecord::valid).collect();
    let left_out = all - runs.len();

    // What there is now is what the newest run says of each thing, or what somebody says.
    let mut now = BTreeMap::new();
    for run in &runs {
        now.extend(versions(run, &question.by));
    }
    now.extend(question.now.clone());

    let mut lines = BTreeMap::<(Option<ExperimentId>, String), Vec<Group>>::new();
    for run in runs {
        let versions = versions(&run, &question.by);
        let groups = lines.entry((run.experiment.clone(), run.arm.clone())).or_default();
        // Who goes back to an old version goes back to its group: more runs tell more.
        match groups.iter_mut().find(|group| group.versions == versions) {
            Some(group) => group.runs.push(run),
            None => groups.push(Group { versions, runs: vec![run] }),
        }
    }
    let comparisons: usize = lines.values().map(|groups| groups.len() - 1).sum();
    let asked = bootstrap.confidence;
    let confidence = shared_confidence(asked, comparisons);
    let sure = bootstrap.with_confidence(confidence);

    let mut histories = Vec::new();
    let mut stale = Vec::new();
    for ((experiment, arm), groups) in lines {
        let last = groups.iter().flat_map(|group| group.runs.iter().map(move |run| (run.started.utc, group)));
        if let Some((measured, group)) = last.max_by_key(|(at, _)| *at) {
            // An arm that never had a tool does not miss it.
            let changed: Vec<Difference> = differences(&group.versions, &now)
                .into_iter()
                .filter(|one| group.versions.contains_key(&one.what))
                .collect();
            if !changed.is_empty() {
                stale.push(Stale { experiment: experiment.clone(), arm: arm.clone(), changed, measured });
            }
        }
        let mut eras: Vec<Era> = Vec::new();
        for (at, group) in groups.iter().enumerate() {
            let times = || group.runs.iter().map(|run| run.started.utc);
            let (Some(from), Some(to)) = (times().min(), times().max()) else { continue };
            let change = at.checked_sub(1).map(|before| change(&groups[before], group, question, &sure)).transpose()?;
            eras.push(Era {
                versions: group.versions.clone(),
                from,
                to,
                // The mean with the failures inside is of many runs. What one run says is its time.
                side: Side::of(&group.runs, if metric == "rmst_ms" { "tvc_ms" } else { metric }, bootstrap),
                change,
            });
        }
        histories.push(History { experiment, arm, eras });
    }

    let mut notes = Vec::new();
    if comparisons > 1 {
        notes.push(format!(
            "there are {comparisons} comparisons, so each one has to be sure at {:.2}% for all of them together to be at \
             {}",
            confidence * 100.0,
            say::percent(asked)
        ));
    }
    if comparisons > 0 {
        notes.push(
            "what was measured before and after a change was measured on other days, so the service or the network may \
             be the reason too: an experiment with both versions at once tells them apart"
                .to_owned(),
        );
    }
    if left_out > 0 {
        notes
            .push(format!("left out, because they were stopped or cannot be compared: {}", say::many(left_out, "run")));
    }
    Ok(Regressions {
        dataset: question.dataset,
        metric: metric.to_owned(),
        histories,
        stale,
        comparisons,
        confidence,
        left_out,
        notes,
    })
}

/// What a change did, with the runs before and after it.
fn change(before: &Group, after: &Group, question: &Question, bootstrap: &Bootstrap) -> Result<Change> {
    // Blocks before and after have nothing to do with each other, so they cannot have the same numbers.
    let next = before.runs.iter().map(|run| run.block).max().map_or(0, |last| last.saturating_add(1));
    let mut renamed: BTreeMap<u32, u32> = BTreeMap::new();
    let mut later = after.runs.clone();
    for run in &mut later {
        let fresh = next.saturating_add(renamed.len() as u32);
        run.block = *renamed.entry(run.block).or_insert(fresh);
    }
    let found = compare(&before.runs, &later, &question.metric, None, bootstrap)?;
    let speedup = if question.metric == "rmst_ms" {
        found.restricted.as_ref().and_then(|restricted| restricted.speedup)
    } else {
        found.speedup
    };
    let rate = |side: &Side| (side.accepted as u64, side.runs as u64);
    let quality = newcombe(rate(&found.candidate), rate(&found.baseline), bootstrap.confidence);
    let blocks = |runs: &[RunRecord]| runs.iter().map(|run| run.block).collect::<std::collections::BTreeSet<_>>().len();
    let (few_before, few_after) = (blocks(&before.runs), blocks(&after.runs));

    let mut why = Vec::new();
    let (mut worse, mut better) = (false, false);
    let enough = few_before >= FEWEST_BLOCKS && few_after >= FEWEST_BLOCKS;
    if found.tasks.is_empty() {
        why.push("nothing was measured both before and after".to_owned());
    }
    if !enough {
        why.push(format!(
            "{} before and {few_after} after, and it takes {FEWEST_BLOCKS} of each",
            say::many(few_before, "block")
        ));
    }
    if let (Some(speedup), true) = (&speedup, enough) {
        // As a part of what it was: a time that goes from 10 to 11 is 10% worse, and a speed from 10 to 9 too.
        let worse_by = |times: f64| if found.more_is_better { 1.0 - times } else { 1.0 / times - 1.0 };
        worse |= worse_by(speedup.high) > question.margin;
        better |= worse_by(speedup.low) < -question.margin;
        why.push(format!("{} as good", say::interval(Some(speedup), say::times)));
    } else if enough && !found.tasks.is_empty() {
        why.push("there are too few accepted runs for an interval".to_owned());
    }
    if let Some(quality) = &quality {
        if quality.high < 0.0 {
            worse = true;
        }
        if quality.estimate != 0.0 {
            why.push(format!(
                "accepted: {} of {} before, {} of {} after",
                found.baseline.accepted, found.baseline.runs, found.candidate.accepted, found.candidate.runs
            ));
        }
    }
    let versions = differences(&before.versions, &after.versions);
    if versions.len() > 1 {
        why.push(format!("{} things changed at once, so nobody knows which one did it", versions.len()));
    }
    let verdict = match (worse, better, enough && speedup.is_some()) {
        (true, _, _) => Moved::Worse,
        (_, true, _) => Moved::Better,
        (_, _, true) => Moved::CannotTell,
        _ => Moved::TooFew,
    };
    Ok(Change { versions, speedup, quality, verdict, why: why.join("; ") })
}

/// A difference in words.
fn from_to(all: &[Difference]) -> String {
    all.iter().map(|one| format!("{} {} -> {}", one.what, one.one, one.other)).collect::<Vec<_>>().join(", ")
}

impl Regressions {
    /// Whether something surely got worse.
    pub fn worse(&self) -> bool {
        self.changes().any(|(_, change)| change.verdict == Moved::Worse)
    }

    fn changes(&self) -> impl Iterator<Item = (&History, &Change)> {
        self.histories
            .iter()
            .flat_map(|history| history.eras.iter().filter_map(move |era| Some((history, era.change.as_ref()?))))
    }

    /// For people.
    pub fn doc(&self) -> Doc {
        let mut doc = Doc::new();
        doc.title(say::heading(self.dataset, &format!("{} over time", self.metric)));
        if let Some(warning) = say::warning(self.dataset) {
            doc.warning(warning);
        }
        if self.histories.is_empty() {
            doc.text("There are no runs that count.");
        }
        let experiment = |id: &Option<ExperimentId>| id.as_ref().map_or_else(String::new, ToString::to_string);
        for (verdict, name) in [
            (Moved::Worse, "What got worse"),
            (Moved::Better, "What got better"),
            (Moved::CannotTell, "Where nobody can tell a change from noise"),
            (Moved::TooFew, "Where there are too few runs"),
        ] {
            let mut table = Table::new(&["experiment", "arm", "what changed", "what it did"]);
            for (history, change) in self.changes().filter(|(_, change)| change.verdict == verdict) {
                table.row(vec![
                    experiment(&history.experiment),
                    history.arm.clone(),
                    from_to(&change.versions),
                    change.why.clone(),
                ]);
            }
            doc.table(&say::heading(self.dataset, name), table);
        }
        let mut table = Table::new(&["experiment", "arm", "changed since", "last measured"]);
        for one in &self.stale {
            table.row(vec![
                experiment(&one.experiment),
                one.arm.clone(),
                from_to(&one.changed),
                one.measured.strftime("%Y-%m-%d %H:%M UTC").to_string(),
            ]);
        }
        doc.table(&say::heading(self.dataset, "What nobody has measured since a change"), table);
        let mut table = Table::new(&["experiment", "arm", "versions", "from", ">accepted", "median"]);
        for history in &self.histories {
            for era in &history.eras {
                let versions: Vec<String> = era.versions.iter().map(|(what, one)| format!("{what} {one}")).collect();
                table.row(vec![
                    experiment(&history.experiment),
                    history.arm.clone(),
                    versions.join(", "),
                    era.from.strftime("%Y-%m-%d").to_string(),
                    format!("{} of {}", era.side.accepted, era.side.runs),
                    match (&era.side.median, &era.side.summary) {
                        (Some(median), _) => say::interval(Some(median), |value| say::number(&self.metric, value)),
                        (None, Some(summary)) => say::number(&self.metric, summary.median),
                        (None, None) => say::UNKNOWN.to_owned(),
                    },
                ]);
            }
        }
        doc.table(&say::heading(self.dataset, "The whole history"), table);
        doc.list(self.notes.clone());
        doc
    }
}
