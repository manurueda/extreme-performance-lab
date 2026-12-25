//! What the lab keeps: a database to ask questions, what is put away encrypted, and what is deleted when.
//!
//! The files are the truth. Each run has a folder with `run.json`, `events.jsonl` and, if a probe took part,
//! `measures.jsonl`. The database has the same, ready for questions, and can be made again from them at any time
//! ([`Store::rebuild`]). Several programs can use it at once.
//!
//! ```
//! use lab_core::{lab::Lab, run::{Dataset, example}};
//! use lab_store::{Store, Which};
//! # let folder = tempfile::tempdir().unwrap();
//! let lab = Lab::open(folder.path()).unwrap();
//! let run = example("A", 1200.0);
//! run.write(&lab.run(&run.run_id)).unwrap();
//!
//! let mut store = Store::open(&lab).unwrap();
//! store.import_all().unwrap();
//! assert_eq!(store.runs(&Which::of(Dataset::Demo).arm("A")).unwrap(), [run]);
//! // Real, simulated and demo numbers are never mixed, unless somebody names them one by one.
//! assert!(store.runs(&Which::of(Dataset::Real)).unwrap().is_empty());
//! ```

pub mod away;
pub mod conversation;
pub mod export;
mod import;
pub mod keep;
mod query;
pub mod rest;
mod schema;

pub use import::{All, Did, Imported};
pub use query::{Groups, MeasureRow, MetricRow, Point, Which};

use lab_core::RunId;
use lab_core::folder::Folder;
use lab_core::lab::Lab;
use rusqlite::Connection;
use std::path::{Path, PathBuf};

/// The file with the events of a run.
pub const EVENTS: &str = "events.jsonl";
/// The file with what the probes of a run printed: a [`lab_core::measure::Measure`] on each line.
pub const MEASURES: &str = "measures.jsonl";
/// The file with the record of a run.
pub const RECORD: &str = "run.json";
/// The file with the experiment as it was when a run of it began.
pub const EXPERIMENT: &str = "experiment.json";

/// What can go wrong here.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A file of the lab cannot be read, or does not say what it should.
    #[error(transparent)]
    Lab(#[from] lab_core::Error),
    /// The database says no.
    #[error("{path}: {source}")]
    Database {
        /// Which one.
        path: PathBuf,
        /// What it said.
        source: rusqlite::Error,
    },
    /// The database is of a newer version of the lab, and this one could spoil it.
    #[error("{path}: version {found} is newer than this program, which knows until {known}")]
    Newer {
        /// Which one.
        path: PathBuf,
        /// Its version.
        found: i64,
        /// The last one that we know.
        known: i64,
    },
    /// Nobody has imported this run.
    #[error("the run {0} is not in the database")]
    NoRun(RunId),
    /// The run is there and its raw events are not.
    #[error("the events of the run {run} are not here: {}", .raw.why())]
    NotHere {
        /// Which run.
        run: RunId,
        /// What became of them.
        raw: Raw,
    },
    /// What has to do with encryption.
    #[error("{0}")]
    Encryption(String),
}

/// What became of the raw events of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Raw {
    /// They are in its folder and in the database.
    Here,
    /// They are in its folder, encrypted. See [`away`].
    Away,
    /// They were there and somebody deleted them. See [`keep`].
    Gone,
    /// There never were any.
    Never,
}

impl Raw {
    fn word(self) -> &'static str {
        match self {
            Self::Here => "here",
            Self::Away => "away",
            Self::Gone => "gone",
            Self::Never => "never",
        }
    }

    fn from_word(word: &str) -> Self {
        match word {
            "here" => Self::Here,
            "away" => Self::Away,
            "gone" => Self::Gone,
            _ => Self::Never,
        }
    }

    fn why(self) -> &'static str {
        match self {
            Self::Here => "they have to be imported again",
            Self::Away => "they were put away encrypted",
            Self::Gone => "they were deleted",
            Self::Never => "nobody wrote any",
        }
    }
}

/// The database of a lab.
#[derive(Debug)]
pub struct Store {
    db: Connection,
    path: PathBuf,
    lab: Lab,
}

impl Store {
    /// Opens the database of this lab, or makes it, readable only by its owner. What is in the folders of the runs gets
    /// in with [`Store::import_all`].
    pub fn open(lab: &Lab) -> Result<Self, Error> {
        let path = lab.database();
        let root = the_lab(lab)?;
        let failed = |source| lab_core::Error::file(&path, source);
        let data = root.enter_or_make("data", 0o700).map_err(failed)?;
        // SQLite would make it readable for everybody.
        match data.create("lab.db", 0o600) {
            Ok(_) => {}
            Err(problem) if problem.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(problem) => return Err(failed(problem).into()),
        }
        // Not even SQLite follows a link here. It means every folder of the path, so it gets the one without links.
        let real = std::fs::canonicalize(lab.root()).map_err(failed)?.join("data/lab.db");
        let db = schema::open(&real)?;
        Ok(Self { db, path: real, lab: lab.clone() })
    }

    /// Makes the database again from the files, whatever was in it. It is also the way out when it is damaged.
    pub fn rebuild(lab: &Lab) -> Result<(Self, All), Error> {
        let mut store = match Self::open(lab) {
            Ok(store) => store,
            Err(Error::Database { source, .. }) if damaged(&source) => {
                let data = the_lab(lab)?.enter("data").map_err(|source| lab_core::Error::file(lab.data(), source))?;
                for name in ["lab.db", "lab.db-wal", "lab.db-shm"] {
                    data.remove(name).map_err(|source| lab_core::Error::file(lab.data().join(name), source))?;
                }
                Self::open(lab)?
            }
            Err(problem) => return Err(problem),
        };
        store.forget_everything()?;
        let all = store.import_all()?;
        Ok((store, all))
    }

    /// Where the database is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The lab that it is of.
    pub fn lab(&self) -> &Lab {
        &self.lab
    }

    /// Says where it happened.
    fn said<T>(&self, result: rusqlite::Result<T>) -> Result<T, Error> {
        result.map_err(|source| Error::Database { path: self.path.clone(), source })
    }
}

/// Whether the file is not a database any more.
fn damaged(problem: &rusqlite::Error) -> bool {
    matches!(
        problem.sqlite_error_code(),
        Some(rusqlite::ErrorCode::NotADatabase | rusqlite::ErrorCode::DatabaseCorrupt)
    )
}

/// The folder of the lab. The person says where it is, so its own links are followed, and none that is inside.
fn the_lab(lab: &Lab) -> Result<Folder, Error> {
    Folder::open(lab.root()).map_err(|source| lab_core::Error::file(lab.root(), source).into())
}

/// The folder with all the runs. Nothing if there are none yet.
fn the_runs(lab: &Lab) -> Result<Option<Folder>, Error> {
    match the_lab(lab)?.enter("data").and_then(|data| data.enter("runs")) {
        Ok(runs) => Ok(Some(runs)),
        Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(problem) => Err(lab_core::Error::file(lab.runs(), problem).into()),
    }
}

/// The folder of one run.
fn the_run(lab: &Lab, run: &RunId) -> Result<Folder, Error> {
    let failed = |source| Error::from(lab_core::Error::file(lab.run(run), source));
    let runs = the_runs(lab)?.ok_or_else(|| failed(std::io::ErrorKind::NotFound.into()))?;
    runs.enter(run.as_str()).map_err(failed)
}
