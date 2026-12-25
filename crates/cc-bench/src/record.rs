//! What is written down of a run: its folder, its events and its record.
//!
//! The folder is there from the beginning, and `run.json` is the last thing that goes into it. So a folder without one is
//! of a run that goes on, or of one that nobody could finish. Then what has the conversation goes: see
//! [`lab_store::conversation`].

use crate::files;
use crate::own_lab::Turns;
use anyhow::{Context, Result};
use lab_core::clock::{Clock, SystemClock};
use lab_core::environment::Environment;
use lab_core::event::{Body, Event, RunStarted, Source};
use lab_core::folder::Folder;
use lab_core::lab::Lab;
use lab_core::measure::Measure;
use lab_core::run::{Cache, Dataset, Outcome, RuleWas, RunRecord, VERSION};
use lab_core::task::Split;
use lab_core::{ExperimentId, Observed, RunId, Stamp, TaskId, jsonl};
use lab_store::conversation::{self, Gone};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The events of a run, in its folder.
pub const EVENTS: &str = "events.jsonl";
/// What probes said, in the folder of the run.
pub const MEASURES: &str = "measures.jsonl";
/// The experiment as it was then, in the folder of the run.
pub const EXPERIMENT: &str = "experiment.json";

/// Which run it is.
#[derive(Debug, Clone)]
pub struct Which {
    /// The experiment.
    pub experiment: ExperimentId,
    /// Where the numbers come from.
    pub dataset: Dataset,
    /// The arm.
    pub arm: String,
    /// The task, and in which half it is.
    pub task: Option<(TaskId, Split)>,
    /// The block.
    pub block: u32,
    /// Which repetition of its arm.
    pub repetition: u32,
    /// The place in the order.
    pub order: u32,
    /// Whether the caches have something.
    pub cache: Cache,
    /// How many run at once.
    pub copies: u32,
    /// The time that it has.
    pub horizon_s: f64,
    /// The checks of its task that nobody may break.
    pub critical: Vec<String>,
}

/// A run that goes on.
#[derive(Debug)]
pub struct Going {
    /// Its name.
    pub id: RunId,
    /// Its folder.
    pub folder: PathBuf,
    which: Which,
    host: Option<lab_core::HostId>,
    events: Mutex<jsonl::Writer>,
    /// The lab, if what has the conversation goes when the run ends.
    goes: Option<Lab>,
}

/// How a run ended, and what was found out.
#[derive(Debug, Clone)]
pub struct Found {
    /// How it ended.
    pub outcome: Outcome,
    /// When it began: t0 if there was a prompt.
    pub started: Stamp,
    /// Where it ran.
    pub environment: Environment,
    /// t1 − t0, if the work was accepted.
    pub tvc_ms: Option<f64>,
    /// Until the first delivery.
    pub first_delivery_ms: Option<f64>,
    /// What the checks took.
    pub validation_ms: Option<f64>,
    /// The tokens.
    pub usage: Observed<lab_core::event::Usage>,
    /// The cost.
    pub cost_usd: Observed<f64>,
    /// Everything else.
    pub metrics: BTreeMap<String, Observed<f64>>,
    /// Why it cannot be compared.
    pub problems: Vec<String>,
    /// Whether each rule of the experiment was kept.
    pub rules: BTreeMap<String, Observed<RuleWas>>,
}

impl Found {
    /// Something that is not about Claude Code, or that never got there.
    pub fn new(outcome: Outcome, started: Stamp, environment: Environment) -> Self {
        let none = "no model took part";
        Self {
            outcome,
            started,
            environment,
            tvc_ms: None,
            first_delivery_ms: None,
            validation_ms: None,
            usage: Observed::unknown(none),
            cost_usd: Observed::unknown(none),
            metrics: BTreeMap::new(),
            problems: Vec::new(),
            rules: BTreeMap::new(),
        }
    }

    /// Adds a number that somebody measured.
    pub fn metric(&mut self, name: &str, value: f64) {
        self.metrics.insert(name.to_owned(), Observed::Known(value));
    }
}

impl Going {
    /// Makes the folder of a new run, with the experiment as it is, and says that it begins.
    pub fn begin(lab: &Lab, which: Which, experiment: &impl serde::Serialize) -> Result<Self> {
        Self::begin_in(&lab.runs(), which, experiment)
    }

    /// The same, in another place: what is only to warm up is not kept with the others.
    pub fn begin_in(runs: &Path, which: Which, experiment: &impl serde::Serialize) -> Result<Self> {
        let id = RunId::fresh();
        let folder = runs.join(id.as_str());
        let events = jsonl::Writer::open(folder.join(EVENTS))?;
        jsonl::replace(&folder.join(EXPERIMENT), &serde_json::to_vec_pretty(experiment)?)?;
        let going = Self { id, folder, which, host: cc_host::host_id(), events: Mutex::new(events), goes: None };
        going.event(
            SystemClock.now(),
            Body::RunStarted(RunStarted {
                experiment: Some(going.which.experiment.clone()),
                arm: Some(going.which.arm.clone()),
                task: going.which.task.as_ref().map(|(task, _)| task.clone()),
                block: Some(going.which.block),
                boot: cc_host::boot_id(),
            }),
        )?;
        Ok(going)
    }

    /// Goes on with the run of this folder, that has no record yet.
    pub fn again(folder: PathBuf, which: Which) -> Result<Self> {
        let id = RunId::new(folder.file_name().unwrap_or_default().to_string_lossy());
        let events = Mutex::new(jsonl::Writer::open(folder.join(EVENTS))?);
        Ok(Self { id, folder, which, host: cc_host::host_id(), events, goes: None })
    }

    /// Says what becomes of the files with the conversation when there is a record: they go or, for this reason, stay. It
    /// is in the folder too, for whoever finds it after this program was killed.
    pub fn conversation(&mut self, lab: &Lab, stays: Option<&str>) -> Result<()> {
        let mark = self.folder.join(conversation::STAYS);
        if let Some(why) = stays {
            jsonl::replace(&mark, format!("{why}\n").as_bytes())?;
        }
        // Whoever goes on with a session goes on with what was said when it began.
        self.goes = (!mark.exists()).then(|| lab.clone());
        Ok(())
    }

    /// Writes down something that we did ourselves.
    pub fn event(&self, at: Stamp, body: Body) -> Result<()> {
        let source = match body {
            Body::HostSample(_) | Body::ProcessSample(_) => Source::Host,
            _ => Source::Harness,
        };
        let event = Event { run_id: Some(self.id.clone()), host_id: self.host.clone(), ..Event::new(at, source, body) };
        self.events.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).write(&event)?;
        Ok(())
    }

    /// Writes down the turns that the builds of this run had, and only those that were asked for in `between`, if somebody
    /// says it. If nobody can know all of them, it gives the metric that says so.
    pub(crate) fn turns(
        &self,
        turns: &Turns,
        last: u64,
        between: Option<(Stamp, Stamp)>,
    ) -> Result<Option<(String, Observed<f64>)>> {
        match turns.of(&self.id, last, between) {
            Ok(events) => {
                let mut file = self.events.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                events.iter().try_for_each(|event| file.write(event))?;
                Ok(None)
            }
            Err(why) => {
                self.event(SystemClock.now(), Body::Note { text: why.clone() })?;
                Ok(Some(("queue_ms".to_owned(), Observed::unknown(why))))
            }
        }
    }

    /// Writes down what probes said.
    pub fn measures(&self, measures: &[Measure]) -> Result<()> {
        let mut file = jsonl::Writer::open(self.folder.join(MEASURES))?;
        measures.iter().try_for_each(|measure| file.write(measure))?;
        Ok(())
    }

    /// Writes the record, when everything else is there, and then sends away the files with the conversation.
    pub fn finish(self, found: Found) -> Result<RunRecord> {
        let Self { id, folder, which, events, goes, .. } = self;
        drop(events);
        let (mut hashes, mut gone) = (BTreeMap::new(), BTreeMap::new());
        // What somebody sent away before, because the program was killed or the session was stopped.
        let before = folder.join(conversation::GONE);
        if before.is_file() {
            for one in jsonl::read_all::<Gone>(&before)?.0 {
                hashes.insert(one.name.clone(), one.sha256);
                gone.insert(one.name, one.bytes);
            }
        }
        for entry in files::walk(&folder)?.into_iter().filter(|entry| entry.is.is_file()) {
            if entry.path == Path::new(conversation::STAYS) {
                continue;
            }
            let print = files::fingerprint(&folder.join(&entry.path))
                .with_context(|| format!("{} cannot be read", folder.join(&entry.path).display()))?;
            let name = entry.path.to_string_lossy().into_owned();
            if goes.is_some() && !conversation::stays(&entry.path) {
                gone.insert(name.clone(), entry.is.len());
            } else {
                gone.remove(&name);
            }
            hashes.insert(name, print);
        }
        let (task, split) = which.task.unzip();
        let record = RunRecord {
            v: VERSION,
            run_id: id,
            dataset: which.dataset,
            experiment: Some(which.experiment),
            arm: which.arm,
            task,
            split,
            block: which.block,
            repetition: which.repetition,
            order: which.order,
            cache: which.cache,
            copies: which.copies,
            started: found.started,
            environment: found.environment,
            outcome: found.outcome,
            horizon_ms: which.horizon_s * 1e3,
            tvc_ms: found.tvc_ms,
            first_delivery_ms: found.first_delivery_ms,
            validation_ms: found.validation_ms,
            usage: found.usage,
            cost_usd: found.cost_usd,
            metrics: found.metrics,
            problems: found.problems,
            critical: which.critical,
            rules: found.rules,
            files: hashes,
            gone,
        };
        record.write(&folder)?;
        // From here on the record says what happens to them, so whoever finds this halfway can end it.
        if let Some(lab) = goes {
            let open = Folder::open(&folder).with_context(|| folder.display().to_string())?;
            for problem in conversation::send_away(&lab, &open, record.gone.keys().map(String::as_str)) {
                eprintln!("cc-bench: {problem}");
            }
        }
        files::remove(&folder.join(conversation::STAYS))?;
        Ok(record)
    }
}

/// The records of an experiment that are in the lab, with their folders.
pub fn of(lab: &Lab, experiment: &ExperimentId) -> Result<Vec<(PathBuf, RunRecord)>> {
    let runs = lab.runs();
    if !runs.is_dir() {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for entry in std::fs::read_dir(&runs).with_context(|| format!("{} cannot be read", runs.display()))? {
        let folder = entry?.path();
        if !folder.join("run.json").is_file() {
            continue;
        }
        let record = RunRecord::read(&folder)?;
        if record.experiment.as_ref() == Some(experiment) {
            found.push((folder, record));
        }
    }
    found.sort_by(|(_, one), (_, other)| (one.order, &one.run_id).cmp(&(other.order, &other.run_id)));
    Ok(found)
}
