//! Questions, and answers with types.

use crate::{EXPERIMENT, Error, Raw, Store};
use jiff::Timestamp;
use lab_core::environment::Environment;
use lab_core::event::Event;
use lab_core::experiment::Experiment;
use lab_core::measure::Measure;
use lab_core::run::{Dataset, RunRecord};
use lab_core::{ExperimentId, Observed, RunId, TaskId};
use rusqlite::types::{ToSql, Value};
use rusqlite::{OptionalExtension, Row, params_from_iter};
use serde::de::DeserializeOwned;
use std::collections::{BTreeMap, BTreeSet};

/// Which runs a question is about.
///
/// It begins with where the numbers come from, and there is no way to say "all of them": whoever wants to see real and
/// simulated ones together names both, and each answer says which one it is of.
///
/// ```
/// use lab_core::run::Dataset;
/// use lab_store::Which;
/// let which = Which::of(Dataset::Real).experiment("EXP-0001").arm("zsh -f").valid();
/// let both = Which::of(Dataset::Real).and(Dataset::Simulated);
/// # let _ = (which, both);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Which {
    datasets: BTreeSet<Dataset>,
    experiment: Option<ExperimentId>,
    arm: Option<String>,
    task: Option<TaskId>,
    claude: Option<String>,
    since: Option<Timestamp>,
    until: Option<Timestamp>,
    valid: bool,
}

impl Which {
    /// The runs of this dataset.
    pub fn of(dataset: Dataset) -> Self {
        Self {
            datasets: [dataset].into(),
            experiment: None,
            arm: None,
            task: None,
            claude: None,
            since: None,
            until: None,
            valid: false,
        }
    }

    /// And those of this one too.
    pub fn and(mut self, dataset: Dataset) -> Self {
        self.datasets.insert(dataset);
        self
    }

    /// Only of this experiment.
    pub fn experiment(mut self, id: impl Into<ExperimentId>) -> Self {
        self.experiment = Some(id.into());
        self
    }

    /// Only of this arm.
    pub fn arm(mut self, name: impl Into<String>) -> Self {
        self.arm = Some(name.into());
        self
    }

    /// Only of this task.
    pub fn task(mut self, id: impl Into<TaskId>) -> Self {
        self.task = Some(id.into());
        self
    }

    /// Only with this version of Claude Code.
    pub fn claude(mut self, version: impl Into<String>) -> Self {
        self.claude = Some(version.into());
        self
    }

    /// Only those that began at this moment or later.
    pub fn since(mut self, when: Timestamp) -> Self {
        self.since = Some(when);
        self
    }

    /// Only those that began before this moment.
    pub fn until(mut self, when: Timestamp) -> Self {
        self.until = Some(when);
        self
    }

    /// Only those that go into the statistics: see [`RunRecord::valid`].
    pub fn valid(mut self) -> Self {
        self.valid = true;
        self
    }

    /// The condition for the table `runs`, and what goes in it. No word of anybody gets into the text.
    fn condition(&self) -> (String, Vec<Value>) {
        let marks = vec!["?"; self.datasets.len()].join(", ");
        let mut text = format!("runs.dataset IN ({marks})");
        let mut values: Vec<_> = self.datasets.iter().map(|one| Value::from(one.to_string())).collect();
        let mut and = |condition: &str, value: Option<Value>| {
            if let Some(value) = value {
                text.push_str(" AND ");
                text.push_str(condition);
                values.push(value);
            }
        };
        and("runs.experiment = ?", self.experiment.as_ref().map(|one| one.to_string().into()));
        and("runs.arm = ?", self.arm.clone().map(Value::from));
        and("runs.task = ?", self.task.as_ref().map(|one| one.to_string().into()));
        and("runs.claude = ?", self.claude.clone().map(Value::from));
        and("runs.started_us >= ?", self.since.map(|when| when.as_microsecond().into()));
        and("runs.started_us < ?", self.until.map(|when| when.as_microsecond().into()));
        if self.valid {
            text.push_str(" AND runs.valid");
        }
        (text, values)
    }
}

/// A metric of one run, and what one needs to put it next to others.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Point {
    /// Which run.
    pub run_id: RunId,
    /// Where the number comes from.
    pub dataset: Dataset,
    /// When the run began.
    pub at: Timestamp,
    /// Of which experiment, if it was of one.
    pub experiment: Option<ExperimentId>,
    /// The arm.
    pub arm: String,
    /// The task, if there was one.
    pub task: Option<TaskId>,
    /// How it ended, in one word.
    pub outcome: String,
    /// Whether it goes into the statistics.
    pub valid: bool,
    /// The number, or why there is none.
    pub value: Observed<f64>,
    /// The version of Claude Code, if it took part.
    pub claude: Option<String>,
    /// Where it ran.
    pub environment: Environment,
}

/// One number of one run.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct MetricRow {
    /// Which run.
    pub run_id: RunId,
    /// Where the number comes from.
    pub dataset: Dataset,
    /// Of which experiment, if it was of one.
    pub experiment: Option<ExperimentId>,
    /// The arm.
    pub arm: String,
    /// The task, if there was one.
    pub task: Option<TaskId>,
    /// Its name in `docs/metrics.md`.
    pub name: String,
    /// The number, or why there is none.
    pub value: Observed<f64>,
}

/// What a probe printed in a run.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct MeasureRow {
    /// Which run.
    pub run_id: RunId,
    /// Where the numbers come from.
    pub dataset: Dataset,
    /// The arm.
    pub arm: String,
    /// What it printed.
    pub measure: Measure,
}

/// Runs by their arm and their task.
pub type Groups = BTreeMap<(String, Option<TaskId>), Vec<RunRecord>>;

impl Store {
    /// These runs, from the oldest to the newest.
    pub fn runs(&self, which: &Which) -> Result<Vec<RunRecord>, Error> {
        let (condition, values) = which.condition();
        let ask = format!("SELECT record FROM runs WHERE {condition} ORDER BY started_us, place, run_id");
        self.ask(&ask, &values, |row| json(row, 0))
    }

    /// These runs by arm and task, and inside of each from the oldest to the newest.
    pub fn by_arm_and_task(&self, which: &Which) -> Result<Groups, Error> {
        let mut all = Groups::new();
        for run in self.runs(which)? {
            all.entry((run.arm.clone(), run.task.clone())).or_default().push(run);
        }
        Ok(all)
    }

    /// One run by its name.
    pub fn run(&self, run: &RunId) -> Result<RunRecord, Error> {
        let ask = "SELECT record FROM runs WHERE run_id = ?";
        self.said(self.db.query_row(ask, [run.as_str()], |row| json(row, 0)).optional())?
            .ok_or_else(|| Error::NoRun(run.clone()))
    }

    /// What became of the raw events of a run, and what whoever reads its numbers has to know.
    pub fn state(&self, run: &RunId) -> Result<(Raw, Vec<String>), Error> {
        let ask = "SELECT raw, notes FROM runs WHERE run_id = ?";
        let state = self
            .db
            .query_row(ask, [run.as_str()], |row| Ok((Raw::from_word(&row.get::<_, String>(0)?), json(row, 1)?)));
        self.said(state.optional())?.ok_or_else(|| Error::NoRun(run.clone()))
    }

    /// The events of a run, by its clock. What happened at the same moment stays in the order in which it was written.
    pub fn events(&self, run: &RunId) -> Result<Vec<Event>, Error> {
        let mut all = Vec::new();
        self.each_event(run, |event| all.push(event))?;
        Ok(all)
    }

    /// The same, one at a time, for a run that lasted a whole day.
    pub fn each_event(&self, run: &RunId, mut each: impl FnMut(Event)) -> Result<(), Error> {
        let (raw, _) = self.state(run)?;
        if raw != Raw::Here {
            return Err(Error::NotHere { run: run.clone(), raw });
        }
        let mut read = || {
            let mut ask = self.db.prepare_cached("SELECT line FROM events WHERE run_id = ? ORDER BY mono_ns, n")?;
            let mut rows = ask.query([run.as_str()])?;
            while let Some(row) = rows.next()? {
                each(json(row, 0)?);
            }
            Ok(())
        };
        self.said(read())
    }

    /// A metric over time, from the oldest to the newest, with what it was measured with. A run that does not have it
    /// is not there; one that says why it does not know is.
    pub fn history(&self, metric: &str, which: &Which) -> Result<Vec<Point>, Error> {
        let (condition, mut values) = which.condition();
        let ask = format!(
            "SELECT runs.run_id, runs.dataset, runs.experiment, runs.arm, runs.task, m.state, m.value, m.words,
                 runs.outcome, runs.valid, runs.claude, runs.record -> '$.environment', runs.record ->> '$.started.utc'
             FROM runs JOIN metrics m USING (run_id) WHERE {condition} AND m.name = ?
             ORDER BY runs.started_us, runs.place, runs.run_id"
        );
        values.push(metric.to_owned().into());
        self.ask(&ask, &values, |row| {
            let at: String = row.get(12)?;
            Ok(Point {
                run_id: RunId::new(row.get::<_, String>(0)?),
                dataset: dataset(row, 1)?,
                at: at.parse().map_err(|why| wrong(12, why))?,
                experiment: row.get::<_, Option<String>>(2)?.map(ExperimentId::new),
                arm: row.get(3)?,
                task: row.get::<_, Option<String>>(4)?.map(TaskId::new),
                value: observed(row, 5)?,
                outcome: row.get(8)?,
                valid: row.get(9)?,
                claude: row.get(10)?,
                environment: json(row, 11)?,
            })
        })
    }

    /// Every number of these runs.
    pub fn metrics(&self, which: &Which) -> Result<Vec<MetricRow>, Error> {
        let (condition, values) = which.condition();
        let ask = format!(
            "SELECT runs.run_id, runs.dataset, runs.experiment, runs.arm, runs.task, m.state, m.value, m.words, m.name
             FROM runs JOIN metrics m USING (run_id) WHERE {condition}
             ORDER BY runs.started_us, runs.place, runs.run_id, m.name"
        );
        self.ask(&ask, &values, |row| {
            Ok(MetricRow {
                run_id: RunId::new(row.get::<_, String>(0)?),
                dataset: dataset(row, 1)?,
                experiment: row.get::<_, Option<String>>(2)?.map(ExperimentId::new),
                arm: row.get(3)?,
                task: row.get::<_, Option<String>>(4)?.map(TaskId::new),
                value: observed(row, 5)?,
                name: row.get(8)?,
            })
        })
    }

    /// What the probes of these runs printed: all of them, or only one such as `net.tls`.
    pub fn measures(&self, which: &Which, probe: Option<&str>) -> Result<Vec<MeasureRow>, Error> {
        let (condition, mut values) = which.condition();
        let ask = format!(
            "SELECT runs.run_id, runs.dataset, runs.arm, m.line FROM runs JOIN measures m USING (run_id)
             WHERE {condition} AND (?{p} IS NULL OR m.probe = ?{p})
             ORDER BY runs.started_us, runs.place, runs.run_id, m.n",
            p = values.len() + 1
        );
        values.push(probe.map(str::to_owned).into());
        self.ask(&ask, &values, |row| {
            Ok(MeasureRow {
                run_id: RunId::new(row.get::<_, String>(0)?),
                dataset: dataset(row, 1)?,
                arm: row.get(2)?,
                measure: json(row, 3)?,
            })
        })
    }

    /// Every experiment, by its id.
    pub fn experiments(&self) -> Result<Vec<Experiment>, Error> {
        self.ask("SELECT body FROM experiments ORDER BY id", &[], |row| json(row, 0))
    }

    /// One experiment by its id.
    pub fn experiment(&self, id: &ExperimentId) -> Result<Option<Experiment>, Error> {
        let ask = "SELECT body FROM experiments WHERE id = ?";
        self.said(self.db.query_row(ask, [id.as_str()], |row| json(row, 0)).optional())
    }

    /// The experiment as it was when this run began, if the folder of the run still says it. The file of the experiment
    /// can say something else by now, and what would convince somebody is decided before measuring.
    pub fn as_it_ran(&self, run: &RunId) -> Result<Option<Experiment>, Error> {
        let path = self.lab.run(run).join(EXPERIMENT);
        let found = match crate::the_runs(&self.lab)? {
            Some(runs) => runs.enter(run.as_str()).and_then(|folder| folder.read(EXPERIMENT)),
            None => return Ok(None),
        };
        match found.and_then(|file| crate::import::whole(&file)) {
            Ok(text) => {
                let found = serde_json::from_str(&text);
                Ok(Some(found.map_err(|problem| lab_core::Error::content(path, problem))?))
            }
            Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(problem) => Err(lab_core::Error::file(path, problem).into()),
        }
    }

    fn ask<T>(&self, ask: &str, values: &[Value], read: impl Fn(&Row) -> rusqlite::Result<T>) -> Result<Vec<T>, Error> {
        let all = || {
            let mut ask = self.db.prepare_cached(ask)?;
            let values = params_from_iter(values.iter().map(|value| value as &dyn ToSql));
            ask.query_map(values, |row| read(row))?.collect()
        };
        self.said(all())
    }
}

/// A column that is not what we wrote.
fn wrong(column: usize, why: impl std::error::Error + Send + Sync + 'static) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(column, rusqlite::types::Type::Text, Box::new(why))
}

fn json<T: DeserializeOwned>(row: &Row, column: usize) -> rusqlite::Result<T> {
    let text = row.get_ref(column)?.as_str().map_err(|why| wrong(column, why))?;
    serde_json::from_str(text).map_err(|why| wrong(column, why))
}

fn dataset(row: &Row, column: usize) -> rusqlite::Result<Dataset> {
    serde_json::from_value(row.get::<_, String>(column)?.into()).map_err(|why| wrong(column, why))
}

/// The three columns of a number: how we know it, the number and the words.
fn observed(row: &Row, first: usize) -> rusqlite::Result<Observed<f64>> {
    let words = || row.get::<_, Option<String>>(first + 2).map(Option::unwrap_or_default);
    Ok(match row.get::<_, String>(first)?.as_str() {
        "known" => Observed::Known(row.get(first + 1)?),
        "estimated" => Observed::Estimated { value: row.get(first + 1)?, method: words()? },
        _ => Observed::Unknown(words()?),
    })
}
