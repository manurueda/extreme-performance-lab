//! From the runs of a lab to what is written in the register.
//!
//! Only runs that began after the experiment was proposed count: before that, nobody had said what would convince them.
//! Each run is read again from its files, and one whose raw results are not the ones that it says stops everything.

use crate::Refused;
use crate::ledger::{Comparison, Evidence, Found, Life, RunMark, Step};
use crate::register::{Registered, arms, hash};
use anyhow::{Context, Result};
use cc_report::experiment::verdicts;
use jiff::Timestamp;
use lab_core::environment::Environment;
use lab_core::experiment::Experiment;
use lab_core::folder::Folder;
use lab_core::lab::Lab;
use lab_core::run::{Dataset, Outcome, RunRecord};
use lab_core::{HostId, RunId};
use lab_stats::decide::FEWEST_BLOCKS;
use lab_stats::interval::shared_confidence;
use lab_stats::{Bootstrap, Interval};
use lab_store::{Store, Which};
use std::collections::{BTreeMap, BTreeSet};

/// Which runs to look at. What it leaves out is counted, and written down.
#[derive(Debug, Clone, clap::Args)]
pub struct Choice {
    /// Where the numbers come from: `real`, `simulated` or `demo`. Only real ones can be approved.
    #[arg(long, value_name = "DATASET", default_value = "real", value_parser = dataset)]
    pub dataset: Dataset,
    /// Only runs that began at this moment or later, such as `2026-12-24T18:00:00Z`.
    #[arg(long, value_name = "TIME")]
    pub since: Option<Timestamp>,
    /// Only runs of this computer, by its fingerprint.
    #[arg(long, value_name = "HOST")]
    pub host: Option<String>,
}

fn dataset(text: &str) -> Result<Dataset, String> {
    [Dataset::Real, Dataset::Simulated, Dataset::Demo]
        .into_iter()
        .find(|one| one.to_string() == text)
        .ok_or_else(|| "it is real, simulated or demo".to_owned())
}

impl Default for Choice {
    fn default() -> Self {
        Self { dataset: Dataset::Real, since: None, host: None }
    }
}

/// The runs that count for an experiment, and what was left out.
struct Runs {
    all: Vec<RunRecord>,
    notes: Vec<String>,
}

fn runs(lab: &Lab, one: &Registered, life: &Life, choice: &Choice, except: &BTreeSet<RunId>) -> Result<Runs> {
    let id = &one.experiment.id;
    let mut store = Store::open(lab)?;
    let imported = store.import_all()?;
    let mut all = store.runs(&Which::of(choice.dataset).experiment(id.clone()))?;
    let mut notes = Vec::new();
    let mut leave = |all: &mut Vec<RunRecord>, why: &str, out: &dyn Fn(&RunRecord) -> bool| {
        let before = all.len();
        all.retain(|run| !out(run));
        if all.len() < before {
            notes.push(format!("{} runs {why}", before - all.len()));
        }
    };
    let proposed = life.proposed().map(|entry| entry.at);
    leave(&mut all, "began before it was proposed as it is now, and do not count", &|run| {
        proposed.is_some_and(|at| run.started.utc < at)
    });
    leave(&mut all, "are the ones that were measured the first time, and were left out", &|run| {
        except.contains(&run.run_id)
    });
    if let Some(since) = choice.since {
        leave(&mut all, &format!("from before {since} were left out by hand"), &|run| run.started.utc < since);
    }
    if let Some(host) = &choice.host {
        leave(&mut all, &format!("that are not of {host} were left out by hand"), &|run| {
            run.environment.host.as_ref().is_none_or(|one| one.as_str() != host)
        });
    }
    if !imported.problems.is_empty() {
        notes.push(not_read(lab, &imported.problems));
    }
    Ok(Runs { all, notes })
}

/// The files that could not be read. This goes into Git, so it does not say where somebody has their lab.
fn not_read(lab: &Lab, problems: &[(std::path::PathBuf, String)]) -> String {
    let root = format!("{}/", lab.root().display());
    let one = |(path, why): &(std::path::PathBuf, String)| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        format!("{name}: {}", lab_core::private::scrub(&why.replace(&root, "")))
    };
    let which: Vec<_> = problems.iter().take(5).map(one).collect();
    format!("{} files of the lab could not be read: {}", problems.len(), which.join("; "))
}

/// The runs of the baseline, ready to be written down.
pub fn baseline(lab: &Lab, one: &Registered, life: &Life, choice: &Choice) -> Result<Step> {
    let Runs { mut all, notes } = runs(lab, one, life, choice, &BTreeSet::new())?;
    let (baseline, _) = arms(&one.experiment)?;
    all.retain(|run| run.arm == baseline);
    let evidence = evidence(lab, &one.experiment, choice.dataset, &all, notes)?;
    let accepted = all.iter().filter(|run| run.valid() && run.outcome.accepted()).count();
    let mut missing = Vec::new();
    if evidence.blocks < FEWEST_BLOCKS {
        missing.push(format!(
            "`{baseline}` has runs that count in {} blocks, and an interval needs {FEWEST_BLOCKS}",
            evidence.blocks
        ));
    }
    if accepted == 0 {
        missing.push(format!("no run of `{baseline}` was accepted, so there is no time to compare with"));
    }
    missing.extend(evidence.notes.iter().filter(|_| evidence.blocks < FEWEST_BLOCKS).cloned());
    Refused::unless_empty("this is not a baseline", missing)?;
    Ok(Step::Baseline { evidence })
}

/// The comparison of an arm with the baseline.
pub fn measured(lab: &Lab, one: &Registered, life: &Life, choice: &Choice, arm: Option<&str>) -> Result<Comparison> {
    let first = life.last_of(|step| matches!(step, Step::Baseline { .. }));
    let found = compare(lab, one, life, choice, arm, &BTreeSet::new())?;
    // The baseline that was written down has to be one of these same conditions, or it says nothing about them.
    if let Some(baseline) = first.and_then(|entry| entry.step.evidence()) {
        let (then, now) = (&baseline.environment, &found.evidence.environment);
        let mut differences = Vec::new();
        if then.host == now.host {
            different(then, now, &one.experiment.may_differ(), &mut differences);
        }
        differences.iter_mut().for_each(|one| *one = format!("since the baseline, {one}"));
        Refused::unless_empty("the baseline cannot be compared with this, and has to be measured again", differences)?;
    }
    Ok(found)
}

/// The same comparison with runs that nobody had when it was measured.
pub fn reproduced(lab: &Lab, one: &Registered, life: &Life, choice: &Choice) -> Result<Comparison> {
    let first = life.last_of(|step| matches!(step, Step::Measured(_))).map(|entry| &entry.step);
    let (arm, except) = match first {
        Some(Step::Measured(found)) => {
            (Some(found.arm.as_str()), found.evidence.runs.iter().map(|run| run.run.clone()).collect())
        }
        _ => (None, BTreeSet::new()),
    };
    compare(lab, one, life, choice, arm, &except)
}

fn compare(
    lab: &Lab,
    one: &Registered,
    life: &Life,
    choice: &Choice,
    arm: Option<&str>,
    except: &BTreeSet<RunId>,
) -> Result<Comparison> {
    let Runs { mut all, mut notes } = runs(lab, one, life, choice, except)?;
    let experiment = &one.experiment;
    let (baseline, candidates) = arms(experiment)?;
    let arm = match (arm, candidates.as_slice()) {
        (Some(arm), _) if candidates.iter().any(|one| one == arm) => arm.to_owned(),
        (None, [only]) => only.clone(),
        _ => anyhow::bail!("say which one with --arm: {}", candidates.join(", ")),
    };
    all.retain(|run| run.arm == baseline || run.arm == arm);
    if all.is_empty() {
        let mut missing = vec![format!("there are no {} runs of `{baseline}` and `{arm}` that count", choice.dataset)];
        missing.extend(notes);
        return Err(Refused { refused: "there is nothing to compare".into(), missing }.into());
    }
    if experiment.decision.review {
        let arms = [baseline.clone(), arm.clone()];
        let done = cc_prompt::done::kept(lab, &experiment.id)?;
        let review = cc_prompt::done::state(&all, &arms, &done, &experiment.decision);
        if !review.is_done() {
            return Err(Refused::because(
                "the experiment wants a review, and it is not whole without it",
                review.say(),
            )
            .into());
        }
        notes.push(review.say());
    }
    let evidence = evidence(lab, experiment, choice.dataset, &all, notes)?;

    let of = |arm: &str| all.iter().filter(|run| run.arm == arm).collect::<Vec<_>>();
    // `cc-report` says it, so that nobody gets one answer there and another one here.
    let bootstrap = Bootstrap::default();
    let decision = &experiment.decision;
    let verdicts = verdicts(&of(&baseline), &of(&arm), &experiment.metrics, decision, candidates.len(), &bootstrap);
    let mut found = Vec::new();
    for (split, verdict) in verdicts {
        let verdict = verdict?;
        let mut notes = verdict.notes;
        if candidates.len() > 1 {
            notes.push(format!(
                "there are {} candidates, so each interval is at {:.2}%",
                candidates.len(),
                shared_confidence(decision.confidence, candidates.len()) * 100.0
            ));
        }
        let side = |side: &lab_stats::Side| (side.accepted, side.runs);
        found.push(Found {
            split,
            answer: verdict.answer,
            reasons: verdict.reasons,
            improvement: verdict.improvement.filter(finite),
            quality: verdict.quality.filter(finite),
            baseline: side(&verdict.comparison.baseline),
            candidate: side(&verdict.comparison.candidate),
            notes,
        });
    }
    Ok(Comparison { arm, evidence, found })
}

/// JSON has no infinite numbers. The reasons say it in words.
fn finite(interval: &Interval) -> bool {
    [interval.estimate, interval.low, interval.high].iter().all(|number| number.is_finite())
}

/// Checks that these runs are what they say and can be compared with each other, and writes them down.
fn evidence(
    lab: &Lab,
    experiment: &Experiment,
    dataset: Dataset,
    runs: &[RunRecord],
    notes: Vec<String>,
) -> Result<Evidence> {
    let mut marks = Vec::with_capacity(runs.len());
    let mut wrong = Vec::new();
    for run in runs {
        let sha256 = same_files(lab, run, &mut wrong).with_context(|| format!("the run {}", run.run_id))?;
        marks.push(RunMark {
            run: run.run_id.clone(),
            arm: run.arm.clone(),
            outcome: run.outcome.word().to_owned(),
            counts: run.valid(),
            sha256,
        });
    }
    Refused::unless_empty("these runs are not what they were", wrong)?;

    let valid: Vec<_> = runs.iter().filter(|run| run.valid()).collect();
    let allowed = experiment.may_differ();
    let mut differences = Vec::new();
    if let Some(first) = valid.first() {
        for run in &valid[1..] {
            different(&first.environment, &run.environment, &allowed, &mut differences);
        }
    }
    // Two arms are two configurations, or two programs, and one arm with one task is only one.
    let varies: Vec<&str> = experiment.varies.iter().map(String::as_str).collect();
    let mut firsts = BTreeMap::new();
    for run in &valid {
        let first: &Environment = firsts.entry((&run.arm, &run.task)).or_insert(&run.environment);
        for found in first.differences(&run.environment, &varies) {
            // What no two arms may have was said above.
            if !allowed.contains(&found.what.as_str()) {
                continue;
            }
            let text = match found.what.as_str() {
                "claude.configuration" => format!("the configuration of `{}` was not always the same", run.arm),
                what => format!("`{what}` of `{}` was {} and then {}", run.arm, found.one, found.other),
            };
            if !differences.contains(&text) {
                differences.push(text);
            }
        }
    }
    if !differences.is_empty() {
        differences.push(
            "if the experiment is about that, it goes in its `varies`. If not, choose with --host or --since"
                .to_owned(),
        );
    }
    Refused::unless_empty("these runs cannot be compared with each other", differences)?;

    let mut environment = valid.first().map(|run| run.environment.clone()).unwrap_or_default();
    (environment.thermal, environment.memory_pressure, environment.load_1m, environment.power) =
        (None, None, None, None);
    // The first one does not speak for the others.
    if let Some(claude) = &mut environment.claude {
        claude.user_folder = None;
    }
    // This goes into Git, and who gives somebody their connection is theirs. The same one has the same fingerprint.
    if let Some(isp) = &environment.isp {
        let print = lab.sealer()?.fingerprint(isp.as_bytes());
        environment.isp = Some(format!("sealed {}", &print[..16]));
    }
    let blocks: BTreeSet<_> = valid.iter().map(|run| run.block).collect();
    let began = runs.iter().map(|run| run.started.utc).min();
    // Where nothing was delivered, no check looked.
    let checked = |run: &&&RunRecord| matches!(run.outcome, Outcome::Accepted | Outcome::Rejected { .. });
    let named =
        valid.iter().filter(checked).flat_map(|run| run.critical.iter().chain(&experiment.decision.critical_checks));
    let critical = Some(named.collect::<BTreeSet<_>>().len());
    let user_folder = |run: &&RunRecord| run.environment.claude.as_ref()?.user_folder.clone();
    let user_folders = valid.iter().map(user_folder).collect::<Option<BTreeSet<_>>>();
    let hosts: BTreeSet<HostId> = valid.iter().filter_map(|run| run.environment.host.clone()).collect();
    let blocks = blocks.len();
    Ok(Evidence { dataset, hosts, environment, runs: marks, blocks, began, user_folders, critical, notes })
}

/// Adds what is not the same, once for each thing.
fn different(one: &Environment, other: &Environment, allowed: &[&str], all: &mut Vec<String>) {
    for found in one.differences(other, allowed) {
        let text = format!("`{}` was {} and then {}", found.what, found.one, found.other);
        if !all.contains(&text) {
            all.push(text);
        }
    }
}

/// The SHA-256 of the record of a run. Says which of its raw results are not the ones that it says.
fn same_files(lab: &Lab, run: &RunRecord, wrong: &mut Vec<String>) -> Result<String> {
    let folder = Folder::open(lab.root())?.enter("data")?.enter("runs")?.enter(run.run_id.as_str())?;
    for (name, print) in &run.files {
        let file = folder.towards(name.as_ref(), None).and_then(|(folder, name)| folder.read(name));
        match file {
            Ok(file) => {
                if hash(file)? != *print {
                    wrong.push(format!("{}/{name} was changed after the run", run.run_id));
                }
            }
            // Raw results are put away or deleted after a time. Their fingerprint stays.
            Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => {}
            Err(problem) => return Err(problem).with_context(|| name.clone()),
        }
    }
    hash(folder.read(lab_store::RECORD)?)
}

/// What became of the runs that somebody wrote down, on this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Now {
    /// It is here, and it is the same.
    Same,
    /// It is here, and it is another.
    Changed,
    /// It is not here: it was deleted when its time came, or it was never on this computer.
    Absent,
}

/// Whether the record of a run is still the one that was written down.
pub fn now(lab: &Lab, mark: &RunMark) -> Now {
    let folder = Folder::open(lab.root()).and_then(|root| root.enter("data")?.enter("runs")?.enter(mark.run.as_str()));
    match folder.and_then(|folder| folder.read(lab_store::RECORD)).map(hash) {
        Ok(Ok(print)) if print == mark.sha256 => Now::Same,
        Ok(_) => Now::Changed,
        Err(_) => Now::Absent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_goes_into_git_does_not_say_where_the_lab_is() {
        let place = tempfile::tempdir().unwrap();
        let lab = Lab::open(place.path()).unwrap();
        let run = lab.runs().join("r-1");
        std::fs::create_dir_all(&run).unwrap();
        std::fs::write(run.join("run.json"), "{}").unwrap();
        let problems = Store::open(&lab).unwrap().import_all().unwrap().problems;
        assert!(problems[0].1.contains(place.path().to_str().unwrap()), "{problems:?}");
        let said = not_read(&lab, &problems);
        assert!(!said.contains(place.path().to_str().unwrap()) && said.contains("data/runs/r-1/run.json"), "{said}");
        let theirs = not_read(&lab, &[("/x/r-2".into(), "/home/ada/a: no".to_owned())]);
        assert!(!theirs.contains("ada"), "{theirs}");
    }
}
