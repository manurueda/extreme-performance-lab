//! Puts everything together: a command goes in and an answer comes out.

use crate::Error;
use crate::lang::Command;
use crate::log::{self, Log};
use crate::store::{Change, Store};
use crate::{select, snapshot};
use std::path::{Path, PathBuf};

/// The answer to a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    Done,
    Nothing,
    Text(String),
    Number(i64),
    Rows(Vec<String>),
}

/// A database that is open.
pub struct Engine {
    folder: PathBuf,
    generation: u64,
    store: Store,
    log: Log,
}

impl Engine {
    /// Opens the database in this folder, and makes it if there is none.
    pub fn open(folder: &Path) -> Result<Self, Error> {
        std::fs::create_dir_all(folder).map_err(|error| Error::io(folder, error))?;
        let (generation, mut store) = snapshot::read(&folder.join("snapshot"))?.unwrap_or_default();
        let path = folder.join("log");
        let log = match log::read(&path)? {
            Some(read) if read.generation == generation => {
                let log = Log::resume(&path, &read)?;
                read.changes.into_iter().for_each(|change| store.apply(change));
                log
            }
            // The machine stopped between the snapshot and the new log: all that this one has is in the snapshot.
            Some(read) if read.generation < generation => Log::create(&path, generation)?,
            Some(_) => {
                return Err(Error::Damaged { path, offset: 8, what: "its snapshot is not there" });
            }
            None => Log::create(&path, generation)?,
        };
        Ok(Self { folder: folder.to_owned(), generation, store, log })
    }

    pub fn run(&mut self, command: Command) -> Result<Reply, Error> {
        match command {
            Command::Set { key, value } => {
                self.change(Change::Set { key, value })?;
                Ok(Reply::Done)
            }
            Command::Get { key } => {
                Ok(self.store.get(&key).map_or(Reply::Nothing, |value| Reply::Text(value.to_owned())))
            }
            Command::Del { key } => {
                let there = self.store.get(&key).is_some();
                if there {
                    self.change(Change::Delete { key })?;
                }
                Ok(Reply::Number(there.into()))
            }
            Command::Incr { key, by } => {
                let before = match self.store.get(&key).map(str::parse::<i64>) {
                    None => 0,
                    Some(Ok(number)) => number,
                    Some(Err(_)) => return Err(Error::NotANumber { key }),
                };
                let after = before.checked_add(by).ok_or(Error::TooLargeNumber)?;
                self.change(Change::Set { key, value: after.to_string() })?;
                Ok(Reply::Number(after))
            }
            Command::Select(select) => select::run(&select, &self.store),
            Command::Snapshot => {
                let generation = self.generation + 1;
                snapshot::write(&self.folder.join("snapshot"), generation, &self.store)?;
                self.log = Log::create(&self.folder.join("log"), generation)?;
                self.generation = generation;
                Ok(Reply::Done)
            }
        }
    }

    /// First on the disk, then in memory.
    fn change(&mut self, change: Change) -> Result<(), Error> {
        self.log.append(&change)?;
        self.store.apply(change);
        Ok(())
    }
}
