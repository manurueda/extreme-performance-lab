//! From the folder of a run to the database, once however many times somebody asks.

use crate::{EVENTS, Error, MEASURES, RECORD, Raw, Store, the_lab, the_run, the_runs};
use lab_core::event::Event;
use lab_core::experiment::Experiment;
use lab_core::folder::{Folder, Kind, Mark};
use lab_core::measure::Measure;
use lab_core::private::hex;
use lab_core::run::RunRecord;
use lab_core::{Observed, RunId};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

/// The largest record, and the longest line, that we take. A longer one is a mistake, or somebody's joke.
const LARGEST: u64 = 64 << 20;

/// What was done with a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Did {
    /// It was not there, and now it is.
    New,
    /// Its files had changed, and it was read again.
    Again,
    /// It was there already, and its files are the same.
    Nothing,
}

/// How a run got in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    /// What was done.
    pub did: Did,
    /// What became of its events.
    pub raw: Raw,
    /// How many lines of its files nobody could understand.
    pub broken: u64,
    /// What whoever reads the numbers has to know, such as a file that is not the one that the record says.
    pub notes: Vec<String>,
}

/// What [`Store::import_all`] did.
#[derive(Debug, Default)]
pub struct All {
    /// Runs that were not there.
    pub new: u64,
    /// Runs whose files had changed.
    pub again: u64,
    /// Runs that were there already.
    pub same: u64,
    /// Runs whose folder is not there any more.
    pub forgotten: u64,
    /// Folders without a record: the run goes on, or nobody ended it.
    pub unfinished: u64,
    /// Experiments that can be asked for.
    pub experiments: u64,
    /// What could not be read, and why. The rest got in.
    pub problems: Vec<(PathBuf, String)>,
}

impl Store {
    /// Reads one run again if its files have changed, and says what it did.
    pub fn import(&mut self, run: &RunId) -> Result<Imported, Error> {
        let folder = the_run(&self.lab, run)?;
        // Most of the time nothing has changed, and then nobody has to wait for whoever writes.
        let marks = marks(&folder)?;
        if let Some(there) = self.said(there(&self.db, run, &marks))? {
            return Ok(there);
        }
        let path = self.path.clone();
        let said = |source| Error::Database { path: path.clone(), source };
        let change = self.db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(said)?;
        if let Some(there) = there(&change, run, &marks).map_err(said)? {
            return Ok(there);
        }
        let done = Reading { folder: &folder, run, marks: &marks, said: &said, change: &change }.whole()?;
        change.commit().map_err(said)?;
        Ok(done)
    }

    /// Reads what has changed in the whole lab, and forgets the runs whose folder is not there. A run that cannot be
    /// read does not stop the others.
    pub fn import_all(&mut self) -> Result<All, Error> {
        let mut all = All::default();
        let entries = match the_runs(&self.lab)? {
            Some(runs) => runs.entries().map_err(|source| lab_core::Error::file(runs.path(), source))?,
            None => Vec::new(),
        };
        let runs = self.lab.runs();
        for (name, kind) in entries {
            let path = runs.join(&name);
            let Some(run) = name.to_str().filter(|name| !name.starts_with('.')).map(RunId::from) else { continue };
            match kind {
                Kind::Folder => {}
                Kind::Link => {
                    all.problems.push((path, "it is a link, and we do not follow them".to_owned()));
                    continue;
                }
                Kind::File | Kind::Other => continue,
            }
            match self.import(&run) {
                Ok(Imported { did: Did::New, .. }) => all.new += 1,
                Ok(Imported { did: Did::Again, .. }) => all.again += 1,
                Ok(Imported { did: Did::Nothing, .. }) => all.same += 1,
                Err(Error::Lab(lab_core::Error::File { source, .. }))
                    if source.kind() == std::io::ErrorKind::NotFound =>
                {
                    all.unfinished += 1;
                }
                Err(problem @ (Error::Lab(_) | Error::NotHere { .. })) => {
                    all.problems.push((path, problem.to_string()));
                }
                Err(problem) => return Err(problem),
            }
        }
        for run in self.known_runs()? {
            let gone = match the_run(&self.lab, &run) {
                Ok(folder) => matches!(folder.kind(RECORD), Ok(None)),
                Err(Error::Lab(lab_core::Error::File { source, .. })) => source.kind() == std::io::ErrorKind::NotFound,
                Err(_) => false,
            };
            if gone && self.forget(&run)? {
                all.forgotten += 1;
            }
        }
        self.import_experiments(&mut all)?;
        Ok(all)
    }

    /// Takes a run out of the database. Its files stay.
    pub fn forget(&mut self, run: &RunId) -> Result<bool, Error> {
        let gone = self.db.execute("DELETE FROM runs WHERE run_id = ?1", [run.as_str()]);
        Ok(self.said(gone)? > 0)
    }

    pub(crate) fn forget_everything(&mut self) -> Result<(), Error> {
        let done = self.db.execute_batch("BEGIN IMMEDIATE; DELETE FROM runs; DELETE FROM experiments; COMMIT;");
        self.said(done)
    }

    fn known_runs(&self) -> Result<Vec<RunId>, Error> {
        let all = || {
            let mut ask = self.db.prepare("SELECT run_id FROM runs")?;
            ask.query_map([], |row| row.get::<_, String>(0).map(RunId::new))?.collect()
        };
        self.said(all())
    }

    /// The experiments are few, and are read again every time.
    fn import_experiments(&mut self, all: &mut All) -> Result<(), Error> {
        let folder = match the_lab(&self.lab)?.enter("experiments") {
            Ok(folder) => folder,
            Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => {
                return self.said(self.db.execute("DELETE FROM experiments", []).map(|_| ()));
            }
            Err(problem) => return Err(lab_core::Error::file(self.lab.experiments(), problem).into()),
        };
        let mut found = BTreeMap::<String, (String, String)>::new();
        for (name, kind) in folder.entries().map_err(|source| lab_core::Error::file(folder.path(), source))? {
            if kind != Kind::File || Path::new(&name).extension().is_none_or(|end| end != "toml") {
                continue;
            }
            let path = folder.path().join(&name);
            let read = folder.read(&name).and_then(|file| whole(&file)).map_err(|problem| problem.to_string());
            let parsed = read.and_then(|text| toml::from_str::<Experiment>(&text).map_err(|why| why.to_string()));
            let body = parsed.and_then(|one| match serde_json::to_string(&one) {
                Ok(body) => Ok((one.id.to_string(), body)),
                Err(why) => Err(why.to_string()),
            });
            match body {
                Ok((id, body)) => {
                    let file = name.to_string_lossy().into_owned();
                    if let Some((_, first)) = found.get(&id) {
                        all.problems.push((path, format!("{first} has the same id, {id}")));
                    } else {
                        found.insert(id, (body, file));
                    }
                }
                Err(why) => all.problems.push((path, why)),
            }
        }
        all.experiments = found.len() as u64;
        let write = |db: &mut rusqlite::Connection| {
            let change = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            change.execute("DELETE FROM experiments", [])?;
            for (id, (body, file)) in &found {
                change.execute("INSERT INTO experiments (id, file, body) VALUES (?1, ?2, ?3)", [id, file, body])?;
            }
            change.commit()
        };
        let done = write(&mut self.db);
        self.said(done)
    }
}

/// What the files of a run were when we looked, without reading them.
fn marks(folder: &Folder) -> Result<String, Error> {
    let mut all = String::new();
    for name in [RECORD, EVENTS, MEASURES] {
        let failed = |source| lab_core::Error::file(folder.path().join(name), source);
        let mark = match folder.read(name) {
            Ok(file) => Mark::of(&file).map_err(failed)?.to_string(),
            Err(problem) if name != RECORD && problem.kind() == std::io::ErrorKind::NotFound => {
                raw_of(folder, name).map_err(failed)?.word().to_owned()
            }
            Err(problem) => return Err(failed(problem).into()),
        };
        all.push_str(&format!("{name}={mark};"));
    }
    Ok(all)
}

/// What became of a file that is not in the folder. Whether somebody deleted it, only the record can tell.
fn raw_of(folder: &Folder, name: &str) -> std::io::Result<Raw> {
    let away = |(entry, _): &(std::ffi::OsString, Kind)| {
        entry.to_str().is_some_and(|entry| crate::away::original(entry) == Some(name))
    };
    Ok(if folder.entries()?.iter().any(away) { Raw::Away } else { Raw::Never })
}

/// The run as it is in the database, if its files are still the same.
fn there(db: &rusqlite::Connection, run: &RunId, marks: &str) -> rusqlite::Result<Option<Imported>> {
    let mut ask = db.prepare_cached("SELECT raw, broken, notes FROM runs WHERE run_id = ?1 AND marks = ?2")?;
    ask.query_row(params![run.as_str(), marks], |row| {
        Ok(Imported {
            did: Did::Nothing,
            raw: Raw::from_word(&row.get::<_, String>(0)?),
            broken: row.get::<_, i64>(1)?.unsigned_abs(),
            notes: serde_json::from_str(&row.get::<_, String>(2)?).unwrap_or_default(),
        })
    })
    .optional()
}

/// One run that is being read.
struct Reading<'a, F: Fn(rusqlite::Error) -> Error> {
    folder: &'a Folder,
    run: &'a RunId,
    marks: &'a str,
    said: &'a F,
    change: &'a Transaction<'a>,
}

impl<F: Fn(rusqlite::Error) -> Error> Reading<'_, F> {
    fn whole(&self) -> Result<Imported, Error> {
        let record = record(self.folder)?;
        if record.run_id != *self.run {
            let path = self.folder.path().join(RECORD);
            return Err(lab_core::Error::content(path, format!("it is the record of {}", record.run_id)).into());
        }

        let old = self.change.execute("DELETE FROM runs WHERE run_id = ?1", [self.run.as_str()]).map_err(self.said)?;
        self.record(&record).map_err(self.said)?;
        let mut notes = Vec::new();
        let (events, broken_events) = self.lines(EVENTS, &record, &mut notes, |n, line| self.event(n, line))?;
        let (_, broken_measures) = self.lines(MEASURES, &record, &mut notes, |n, line| self.measure(n, line))?;
        let broken = broken_events + broken_measures;
        let words = serde_json::to_string(&notes).unwrap_or_default();
        self.change
            .execute(
                "UPDATE runs SET raw = ?2, broken = ?3, notes = ?4 WHERE run_id = ?1",
                params![self.run.as_str(), events.word(), whole_number(broken), words],
            )
            .map_err(self.said)?;
        Ok(Imported { did: if old > 0 { Did::Again } else { Did::New }, raw: events, broken, notes })
    }

    fn record(&self, record: &RunRecord) -> rusqlite::Result<()> {
        let mut insert = self.change.prepare_cached(
            "INSERT INTO runs (run_id, dataset, experiment, arm, task, block, place, started_us, outcome, valid, claude,
                 record, raw, broken, notes, marks)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 'never', 0, '[]', ?13)",
        )?;
        let json = serde_json::to_string(record).map_err(|why| rusqlite::Error::ToSqlConversionFailure(why.into()))?;
        insert.execute(params![
            record.run_id.as_str(),
            record.dataset.to_string(),
            record.experiment.as_ref().map(|one| one.as_str()),
            record.arm,
            record.task.as_ref().map(|one| one.as_str()),
            record.block,
            record.order,
            record.started.utc.as_microsecond(),
            record.outcome.word(),
            record.valid(),
            record.environment.claude.as_ref().and_then(|claude| claude.version.as_deref()),
            json,
            self.marks,
        ])?;
        let mut insert = self
            .change
            .prepare_cached("INSERT INTO metrics (run_id, name, state, value, words) VALUES (?1, ?2, ?3, ?4, ?5)")?;
        for (name, value) in metrics(record) {
            let (state, number, words) = match &value {
                Observed::Known(value) => ("known", Some(*value), None),
                Observed::Estimated { value, method } => ("estimated", Some(*value), Some(method.as_str())),
                Observed::Unknown(why) => ("unknown", None, Some(why.as_str())),
            };
            insert.execute(params![record.run_id.as_str(), name, state, number, words])?;
        }
        Ok(())
    }

    /// Gives every line of a file to `each`, which says whether it understood it. If the record says what the file was,
    /// and it is another one, that is a note.
    fn lines(
        &self,
        name: &str,
        record: &RunRecord,
        notes: &mut Vec<String>,
        mut each: impl FnMut(u64, &str) -> Result<bool, Error>,
    ) -> Result<(Raw, u64), Error> {
        let path = self.folder.path().join(name);
        let failed = |source| Error::from(lab_core::Error::file(&path, source));
        let expected = record.files.get(name);
        let file = match self.folder.read(name) {
            Ok(file) => file,
            Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => {
                let raw = raw_of(self.folder, name).map_err(failed)?;
                return Ok((if raw == Raw::Never && expected.is_some() { Raw::Gone } else { raw }, 0));
            }
            Err(problem) => return Err(failed(problem)),
        };
        let mut file = Hashing { file: BufReader::with_capacity(1 << 16, file), hash: Sha256::new() };
        let (mut line, mut n, mut broken) = (Vec::new(), 0, 0);
        loop {
            line.clear();
            if file.line(&mut line).map_err(failed)? == 0 {
                break;
            }
            let text = std::str::from_utf8(&line).map(str::trim);
            match text {
                Ok("") => {}
                Ok(text) if each(n, text)? => n += 1,
                _ => broken += 1,
            }
        }
        let found = hex(&file.hash.finalize());
        if expected.is_some_and(|expected| *expected != found) {
            notes.push(format!("{name} is not the file that the record says: it changed after the run"));
        }
        if broken > 0 {
            notes.push(format!("{name} has lines that nobody understands: {broken}"));
        }
        Ok((Raw::Here, broken))
    }

    fn event(&self, n: u64, line: &str) -> Result<bool, Error> {
        let (Ok(event), Ok(words)) = (serde_json::from_str::<Event>(line), serde_json::from_str::<Words>(line)) else {
            return Ok(false);
        };
        self.known_version(EVENTS, event.v, lab_core::event::VERSION)?;
        // The line stays as it was, so what this version does not know is there for the next one.
        let insert = || {
            let mut insert = self.change.prepare_cached(
                "INSERT INTO events (run_id, n, mono_ns, source, kind, session_id, agent_id, line)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?;
            insert.execute(params![
                self.run.as_str(),
                whole_number(n),
                whole_number(event.at.mono_ns),
                words.source,
                words.kind,
                event.session_id.as_ref().map(|one| one.as_str()),
                event.agent_id.as_ref().map(|one| one.as_str()),
                line,
            ])
        };
        insert().map_err(self.said)?;
        Ok(true)
    }

    fn measure(&self, n: u64, line: &str) -> Result<bool, Error> {
        let Ok(measure) = serde_json::from_str::<Measure>(line) else { return Ok(false) };
        self.known_version(MEASURES, measure.v, lab_core::measure::VERSION)?;
        let insert = "INSERT INTO measures (run_id, n, probe, line) VALUES (?1, ?2, ?3, ?4)";
        let done = self
            .change
            .prepare_cached(insert)
            .and_then(|mut insert| insert.execute(params![self.run.as_str(), whole_number(n), measure.probe, line]));
        done.map_err(self.said)?;
        Ok(true)
    }

    fn known_version(&self, name: &str, found: u32, known: u32) -> Result<(), Error> {
        if found <= known {
            return Ok(());
        }
        let why = format!("version {found} is newer than this program");
        Err(lab_core::Error::content(self.folder.path().join(name), why).into())
    }
}

/// Every number of a record by its name in `docs/metrics.md`, those that have a field of their own too.
pub(crate) fn metrics(record: &RunRecord) -> BTreeMap<String, Observed<f64>> {
    let mut all = record.metrics.clone();
    // What the record says that is an estimate, with its method, does not become a measurement here.
    let estimated =
        |name: &str| record.metrics.get(name).filter(|value| matches!(value, Observed::Estimated { .. })).cloned();
    let mut put = |name: &str, value: Observed<f64>| all.insert(name.to_owned(), value);
    let not_accepted = || format!("the work was not accepted: {}", record.outcome.word());
    let tvc = if record.outcome.accepted() { record.tvc_ms } else { None };
    let why = if record.outcome.accepted() { "nobody measured it".to_owned() } else { not_accepted() };
    put("tvc_ms", Observed::from_option(tvc, why));
    let delivered = || Observed::from_option(record.first_delivery_ms, "nothing was delivered");
    put("first_delivery_ms", estimated("first_delivery_ms").unwrap_or_else(delivered));
    put("validation_ms", Observed::from_option(record.validation_ms, "no check ran"));
    put("cost_usd", record.cost_usd.clone());
    for (name, tokens) in [
        ("input_tokens", record.usage.clone().map(|usage| usage.input)),
        ("output_tokens", record.usage.clone().map(|usage| usage.output)),
        ("cache_read_tokens", record.usage.clone().map(|usage| usage.cache_read)),
        ("cache_write_tokens", record.usage.clone().map(|usage| usage.cache_write)),
    ] {
        put(name, tokens.map(|tokens| tokens as f64));
    }
    all
}

/// A file that is read line by line, and what all of it was.
struct Hashing {
    file: BufReader<File>,
    hash: Sha256,
}

impl Hashing {
    fn line(&mut self, line: &mut Vec<u8>) -> std::io::Result<usize> {
        let read = (&mut self.file).take(LARGEST).read_until(b'\n', line)?;
        self.hash.update(&*line);
        if read as u64 == LARGEST {
            return Err(std::io::Error::other("a line is longer than 64 MiB"));
        }
        Ok(read)
    }
}

/// The record in the folder of a run, and never one that a link goes to.
pub(crate) fn record(folder: &Folder) -> Result<RunRecord, Error> {
    let path = folder.path().join(RECORD);
    let text = folder.read(RECORD).and_then(|file| whole(&file));
    let text = text.map_err(|source| lab_core::Error::file(&path, source))?;
    let record: RunRecord = serde_json::from_str(&text).map_err(|why| lab_core::Error::content(&path, why))?;
    if record.v > lab_core::run::VERSION {
        let why = format!("version {} is newer than this program", record.v);
        return Err(lab_core::Error::content(&path, why).into());
    }
    Ok(record)
}

/// All the text of a file that should be small.
pub(crate) fn whole(file: &File) -> std::io::Result<String> {
    let mut text = String::new();
    if file.take(LARGEST).read_to_string(&mut text)? as u64 == LARGEST {
        return Err(std::io::Error::other("it is larger than 64 MiB"));
    }
    Ok(text)
}

/// The two words of a line that are columns. A kind that this version does not know keeps its name.
#[derive(serde::Deserialize)]
struct Words {
    source: String,
    kind: String,
}

/// SQLite has whole numbers until 2⁶³. A machine takes 292 years to get there in nanoseconds.
fn whole_number(number: u64) -> i64 {
    i64::try_from(number).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_estimate_does_not_become_a_measurement() {
        let mut record = lab_core::run::example("A", 100.0);
        record.first_delivery_ms = Some(80.0);
        assert_eq!(metrics(&record)["first_delivery_ms"], Observed::Known(80.0));
        let heard = Observed::estimated(80.0, "when we heard it");
        record.metrics.insert("first_delivery_ms".into(), heard.clone());
        assert_eq!(metrics(&record)["first_delivery_ms"], heard);
    }
}
