//! What is deleted, and when.
//!
//! `lab.toml` says how long things are kept, and nothing goes by itself: [`Store::overdue`] says what would go, a person
//! or a program looks at it, and [`Store::delete`] does it. What is put away encrypted is kept as long as the record of
//! its run, so encrypting is how to keep raw results for longer. What is in `data/` apart from the runs is in
//! [`crate::rest`].
//!
//! ```
//! # use lab_core::{lab::Lab, run::example};
//! # use lab_store::Store;
//! # let folder = tempfile::tempdir().unwrap();
//! # let lab = Lab::open(folder.path()).unwrap();
//! let mut store = Store::open(&lab).unwrap();
//! let plan = store.overdue(jiff::Timestamp::now()).unwrap();
//! for one in &plan.goes {
//!     println!("{one}");
//! }
//! let deleted = store.delete(&plan).unwrap();
//! # assert_eq!(deleted.bytes, 0);
//! ```

use crate::away::ENDING;
use crate::{Error, RECORD, Store, the_run, the_runs};
use jiff::Timestamp;
use lab_core::RunId;
use lab_core::folder::{DEEPEST, Folder, Kind, Mark};
use std::path::{Path, PathBuf};

/// Something that has been there for longer than `lab.toml` says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overdue {
    /// Of which run.
    pub run: RunId,
    /// The whole run with its record, or only its raw results.
    pub whole: bool,
    /// The files that go, from the folder of the run.
    pub files: Vec<PathBuf>,
    /// How large they are, all together.
    pub bytes: u64,
    /// How many days they have been there.
    pub days: i64,
}

impl std::fmt::Display for Overdue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let what = if self.whole { "the whole run" } else { "its raw results" };
        write!(f, "{}: {what}, {} files, {} bytes, {} days old", self.run, self.files.len(), self.bytes, self.days)
    }
}

/// What would go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// When somebody asked. What is deleted is what was overdue then.
    pub at: Timestamp,
    /// What goes.
    pub goes: Vec<Overdue>,
    /// Folders that we could not look into, and why. They stay.
    pub stays: Vec<(PathBuf, String)>,
}

impl Plan {
    /// How much room there would be.
    pub fn bytes(&self) -> u64 {
        self.goes.iter().map(|one| one.bytes).sum()
    }
}

/// What was deleted.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Deleted {
    /// How many files.
    pub files: u64,
    /// How large they were.
    pub bytes: u64,
    /// What has changed since the plan, and stays until the next one.
    pub changed: Vec<RunId>,
}

impl Store {
    /// What has been there for longer than `lab.toml` says. It deletes nothing.
    ///
    /// The age of a run is the one in its record. A folder without a record is of a run that goes on or that nobody
    /// ended: it goes whole when nothing in it has changed for as long as raw results are kept.
    pub fn overdue(&self, now: Timestamp) -> Result<Plan, Error> {
        let mut plan = Plan { at: now, goes: Vec::new(), stays: Vec::new() };
        let Some(runs) = the_runs(&self.lab)? else { return Ok(plan) };
        for (name, kind) in runs.entries().map_err(|source| lab_core::Error::file(runs.path(), source))? {
            let path = runs.path().join(&name);
            let Some(name) = name.to_str().filter(|_| kind == Kind::Folder) else {
                if kind == Kind::Link {
                    plan.stays.push((path, "it is a link, and we do not follow them".to_owned()));
                }
                continue;
            };
            match self.look(&RunId::from(name), now) {
                Ok(found) => plan.goes.extend(found),
                Err(why) => plan.stays.push((path, why.to_string())),
            }
        }
        Ok(plan)
    }

    /// Deletes what the plan says, from the disk and from the database. It looks again before each one: what is not as
    /// it was in the plan stays.
    pub fn delete(&mut self, plan: &Plan) -> Result<Deleted, Error> {
        let mut done = Deleted::default();
        for one in &plan.goes {
            match self.look(&one.run, plan.at) {
                Ok(Some(found)) if found == *one => {}
                _ => {
                    done.changed.push(one.run.clone());
                    continue;
                }
            }
            let folder = the_run(&self.lab, &one.run)?;
            let failed = |path: &Path, source| Error::from(lab_core::Error::file(folder.path().join(path), source));
            if one.whole {
                let runs = the_runs(&self.lab)?.ok_or_else(|| Error::NoRun(one.run.clone()))?;
                runs.remove(one.run.as_str()).map_err(|source| failed(Path::new(""), source))?;
                self.forget(&one.run)?;
            } else {
                for file in &one.files {
                    let gone = folder.towards(file, None).and_then(|(inside, name)| inside.unlink(name));
                    gone.map_err(|source| failed(file, source))?;
                }
                self.import(&one.run)?;
            }
            done.files += one.files.len() as u64;
            done.bytes += one.bytes;
        }
        Ok(done)
    }

    fn look(&self, run: &RunId, now: Timestamp) -> Result<Option<Overdue>, Error> {
        let folder = the_run(&self.lab, run)?;
        let mut files = Vec::new();
        walk(&folder, Path::new(""), &mut files, DEEPEST)
            .map_err(|source| lab_core::Error::file(folder.path(), source))?;
        let ended = folder.kind(RECORD).map_err(|source| lab_core::Error::file(folder.path(), source))?.is_some();
        let since = if ended {
            crate::import::record(&folder)?.started.utc
        } else {
            // An empty folder says nothing of its age, and costs nothing.
            let newest = files.iter().map(|(_, _, changed)| *changed).max();
            match newest.and_then(|changed| Timestamp::from_second(changed).ok()) {
                Some(changed) => changed,
                None => return Ok(None),
            }
        };
        let days = now.duration_since(since).as_secs().div_euclid(24 * 3600);
        let keep = &self.lab.config.keep;
        let after = |limit: u32| days >= i64::from(limit);
        let whole = after(keep.runs_days) || (!ended && after(keep.raw_days));
        if !whole && !after(keep.raw_days) {
            return Ok(None);
        }
        if !whole {
            files.retain(|(path, _, _)| {
                path.as_path() != Path::new(RECORD) && path.extension().is_none_or(|end| end != &ENDING[1..])
            });
            if files.is_empty() {
                return Ok(None);
            }
        }
        let bytes = files.iter().map(|(_, bytes, _)| bytes).sum();
        let files = files.into_iter().map(|(path, _, _)| path).collect();
        Ok(Some(Overdue { run: run.clone(), whole, files, bytes, days }))
    }
}

/// Every file with its size and when anything about it changed. Of a link, only that it is there.
pub(crate) fn walk(
    folder: &Folder,
    at: &Path,
    all: &mut Vec<(PathBuf, u64, i64)>,
    deeper: usize,
) -> std::io::Result<()> {
    for (name, kind) in folder.entries()? {
        let path = at.join(&name);
        match kind {
            Kind::Folder if deeper == 0 => return Err(std::io::Error::other("it is too deep")),
            Kind::Folder => walk(&folder.enter(&name)?, &path, all, deeper - 1)?,
            Kind::File => {
                let mark = Mark::of(&folder.read(&name)?)?;
                all.push((path, mark.bytes, mark.changed.0));
            }
            Kind::Link | Kind::Other => all.push((path, 0, 0)),
        }
    }
    Ok(())
}
