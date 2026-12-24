//! What the page knows.

use crate::experiment::{DATASETS, ExperimentReport, RunRow, judged, report};
use crate::regressions::{Question, Regressions, USUAL, of_runs};
use crate::run::{Live, RunReport};
use crate::scoreboard::{Scoreboard, by_experiment, scoreboard};
use anyhow::Result;
use jiff::Timestamp;
use lab_core::lab::Lab;
use lab_core::private::sha256;
use lab_core::run::{Dataset, RunRecord};
use lab_core::{ExperimentId, RunId};
use lab_stats::{Bootstrap, compare};
use lab_store::{Raw, Store, Which};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// How many pieces the timeline of each run has, at most, when many of them are in one file.
const PIECES: usize = 1200;
/// How many runs that go on are shown.
const LIVE: usize = 32;

/// Everything that is in the page.
#[derive(Debug, Clone, Serialize)]
pub struct Data {
    /// When it was put together.
    pub made: Timestamp,
    /// It goes up each time that something changes.
    pub version: u64,
    /// What the owner of the lab calls the place.
    pub site: Option<String>,
    /// Whether a server is there to say what is new.
    pub live: bool,
    /// The numbers, by where they come from. Only those that have runs.
    pub datasets: Vec<Section>,
    /// The runs that go on.
    pub now: Vec<RunReport>,
    /// Runs with their timeline, when there is no server to ask for them.
    pub timelines: BTreeMap<RunId, RunReport>,
    /// What could not be read.
    pub notes: Vec<String>,
}

/// The numbers of one dataset. They are never next to those of another one.
#[derive(Debug, Clone, Serialize)]
pub struct Section {
    /// Where they come from.
    pub dataset: Dataset,
    /// What whoever reads them has to know, if they are not real.
    pub warning: Option<&'static str>,
    /// Every arm.
    pub scoreboard: Scoreboard,
    /// Every experiment with all of its runs.
    pub experiments: Vec<ExperimentReport>,
    /// The runs of no experiment.
    pub runs: Vec<RunRow>,
    /// What each change of a version did, for each metric that decides.
    pub regressions: Vec<Regressions>,
}

/// Puts the page together, and does not work out again what has not changed.
#[derive(Debug)]
pub struct Builder {
    lab: Lab,
    store: Store,
    bootstrap: Bootstrap,
    reports: BTreeMap<(Dataset, ExperimentId), (String, ExperimentReport)>,
    changes: BTreeMap<(Dataset, String), (String, Regressions)>,
    live: Vec<Live>,
    seen: String,
    version: u64,
}

impl Builder {
    /// For this lab.
    pub fn new(lab: &Lab, bootstrap: Bootstrap) -> Result<Self> {
        Ok(Self {
            lab: lab.clone(),
            store: Store::open(lab)?,
            bootstrap,
            reports: BTreeMap::new(),
            changes: BTreeMap::new(),
            live: Vec::new(),
            seen: String::new(),
            version: 0,
        })
    }

    /// Reads what is new, and puts the page together if something has changed. Nothing if nothing has.
    pub fn look(&mut self, live: bool, now: Timestamp) -> Result<Option<Data>> {
        let all = self.store.import_all()?;
        let mut notes: Vec<String> = all.problems.iter().map(|(path, why)| told(&self.lab, path, why)).collect();
        match Live::look(&self.lab, std::mem::take(&mut self.live), now) {
            Ok(found) => self.live = found,
            Err(problem) => notes.push(format!("the runs that go on cannot be read: {problem}")),
        }

        let mut sections = Vec::new();
        for dataset in DATASETS {
            let runs = self.store.runs(&Which::of(dataset))?;
            if !runs.is_empty() {
                sections.push((dataset, runs));
            }
        }
        // What the page is made of. If all of it is the same, so is the page.
        let definitions = serde_json::to_string(&self.store.experiments()?)?;
        let marks: Vec<(&RunId, u64)> = self.live.iter().map(|one| (one.run(), one.read())).collect();
        let raw: Vec<Raw> = sections
            .iter()
            .flat_map(|(_, runs)| runs)
            .filter_map(|run| Some(self.store.state(&run.run_id).ok()?.0))
            .collect();
        let seen = sha256(serde_json::to_string(&(&sections, &definitions, &marks, &raw, &notes))?.as_bytes());
        if seen == self.seen {
            return Ok(None);
        }

        let mut datasets = Vec::new();
        for (dataset, runs) in sections {
            datasets.push(self.section(dataset, runs)?);
        }
        self.seen = seen;
        self.version += 1;
        Ok(Some(Data {
            made: now,
            version: self.version,
            site: self.lab.config.site.clone(),
            live,
            datasets,
            now: self.live.iter().take(LIVE).map(|one| one.report(&self.store, PIECES)).collect(),
            timelines: BTreeMap::new(),
            notes,
        }))
    }

    fn section(&mut self, dataset: Dataset, runs: Vec<RunRecord>) -> Result<Section> {
        let (groups, alone) = by_experiment(runs.clone());
        let mut experiments = Vec::new();
        for (id, runs) in groups {
            let judged = judged(&self.store, &id, &runs)?;
            let made_of = sha256(serde_json::to_string(&(&judged, &runs))?.as_bytes());
            let key = (dataset, id.clone());
            match self.reports.get(&key) {
                Some((same, found)) if *same == made_of => experiments.push(found.clone()),
                _ => {
                    let requests = crate::levels::requests(&self.store, &runs)?;
                    let found = report(&judged, &id, dataset, runs, &requests, None, &self.bootstrap);
                    self.reports.insert(key, (made_of, found.clone()));
                    experiments.push(found);
                }
            }
        }

        let mut metrics: BTreeSet<String> = experiments.iter().map(|one| one.metric.clone()).collect();
        metrics.retain(|metric| compare::more_is_better(metric).is_some());
        let mut regressions = Vec::new();
        for metric in metrics {
            let key = (dataset, metric.clone());
            let of_metric: Vec<RunRecord> = runs
                .iter()
                .filter(|run| {
                    experiments.iter().any(|one| Some(&one.id) == run.experiment.as_ref() && one.metric == metric)
                })
                .cloned()
                .collect();
            let made_of = sha256(serde_json::to_string(&of_metric)?.as_bytes());
            let known = self.changes.get(&key).filter(|(same, _)| *same == made_of);
            let found = match known {
                Some((_, found)) => found.clone(),
                None => of_runs(of_metric, &question(dataset, metric), &self.bootstrap)?,
            };
            self.changes.insert(key, (made_of, found.clone()));
            regressions.push(found);
        }
        Ok(Section {
            dataset,
            warning: crate::say::warning(dataset),
            scoreboard: scoreboard(dataset, &experiments, alone),
            runs: runs.iter().filter(|run| run.experiment.is_none()).map(|run| RunRow::of(run, &[])).collect(),
            experiments,
            regressions,
        })
    }

    /// The page for a file: with the timelines of the newest runs, at most this many of each dataset.
    pub fn whole(&mut self, now: Timestamp, timelines: usize) -> Result<Data> {
        self.seen.clear();
        let mut data = self.look(false, now)?.unwrap_or(Data {
            made: now,
            version: 0,
            site: None,
            live: false,
            datasets: Vec::new(),
            now: Vec::new(),
            timelines: BTreeMap::new(),
            notes: Vec::new(),
        });
        for dataset in DATASETS {
            let runs = self.store.runs(&Which::of(dataset))?;
            let newest = || runs.iter().rev().map(|run| run.run_id.clone());
            let has_events = |run: &RunId| self.store.state(run).is_ok_and(|(raw, _)| raw == Raw::Here);
            // Those without events have no timeline, and a lot to say of why nobody knows something.
            let chosen: BTreeSet<RunId> =
                newest().filter(has_events).take(timelines).chain(newest().take(timelines)).collect();
            for run in chosen {
                let found = crate::run::report(&self.store, &run, PIECES)?;
                data.timelines.insert(run, found);
            }
        }
        Ok(data)
    }
}

/// What went wrong with a file, without saying where the lab is: a page travels.
fn told(lab: &Lab, path: &std::path::Path, why: &str) -> String {
    let root = format!("{}/", lab.root().display());
    let path = path.strip_prefix(lab.root()).unwrap_or(path).display().to_string();
    let why = why.replace(&root, "");
    if why.starts_with(&path) { why } else { format!("{path}: {why}") }
}

/// What is asked of a metric when nobody says more.
pub fn question(dataset: Dataset, metric: String) -> Question {
    Question {
        dataset,
        metric,
        by: USUAL.map(str::to_owned).to_vec(),
        experiment: None,
        since: None,
        now: BTreeMap::new(),
        margin: 0.05,
    }
}
