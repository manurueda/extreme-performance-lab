//! All that our programs leave in `data/` and `private/` of a lab, and until when it stays.
//!
//! It is one list, so that nothing stays for ever because nobody thought of it: a test looks for every place that a
//! program names, and fails if it is not here. `cc-report prune` goes by it (`lab_store::rest`).
//!
//! Whoever writes for a while in something that has an end holds it ([`append`], [`hold`]), and nobody takes away what
//! somebody holds ([`free`]). The system lets go of it when the program ends, however it ends.

use rustix::fs::{FlockOperation, flock};
use std::fs::{File, Metadata, OpenOptions};
use std::io::Result as Io;
use std::os::fd::AsFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::time::Duration;

/// Until when something stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// Raw results for `raw_days` and records for `runs_days`, by the age of each run.
    Runs,
    /// Raw, and in plain text until somebody archives it. A file goes `raw_days` after somebody last wrote to it. If it is
    /// a folder, that holds for each thing in it.
    Raw,
    /// Raw too: events, one on each line. Those that are older than `raw_days` go.
    Lines,
    /// It can be made again, and this is how to make room.
    Cache(&'static str),
    /// Until a person deletes it, and why.
    Stays(&'static str),
}

/// One thing that our programs write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    /// Where, from the folder of the lab. One that ends in `-` is the beginning of a name.
    pub path: &'static str,
    /// What is there.
    pub what: &'static str,
    /// Until when.
    pub rule: Rule,
}

/// Everything.
pub const PLACES: [Place; 21] = {
    const fn place(path: &'static str, what: &'static str, rule: Rule) -> Place {
        Place { path, what, rule }
    }
    [
        place("data/runs", "the runs", Rule::Runs),
        place("data/lab.db", "the runs, to ask questions", Rule::Stays("it has what the runs still have")),
        place("data/bench.lock", "who runs an experiment", Rule::Stays("it is empty")),
        place("data/scratch.jsonl", "folders that runs have made", Rule::Stays("the next run empties it")),
        place("data/processes.jsonl", "processes that runs have started", Rule::Stays("the next run empties it")),
        place("data/hooks.jsonl", "what hooks were told", Rule::Lines),
        place("data/telemetry.jsonl", "the telemetry of every Claude Code that sends it", Rule::Lines),
        place("data/resources.jsonl", "who had a turn, and when", Rule::Lines),
        place("data/resources.log", "what the queue for builds says", Rule::Raw),
        place("data/logs", "whole outputs of `cc-resources digest`, as they came", Rule::Raw),
        place("data/services", "what the services print, as it comes", Rule::Raw),
        place("data/profiles", "profiles of `cc-host probe deep`", Rule::Raw),
        place("data/reviews", "what reviews said", Rule::Stays("experiments are decided with it")),
        place("data/cache", "results of commands, with what they printed", Rule::Cache("cc-cache gc")),
        place("data/index", "names of the code that was indexed", Rule::Cache("cc-index gc")),
        place(
            "data/git",
            "repositories that tasks begin with",
            Rule::Cache("nothing runs: delete the folder while no experiment does"),
        ),
        place("private/seal.key", "the key of the fingerprints", Rule::Stays("without it they mean nothing")),
        place("private/inventories", "inventories of Claude Code", Rule::Stays("somebody asked for them")),
        place("private/inventory-", "inventories of a machine", Rule::Stays("somebody asked for them")),
        place("private/changes", "changes that are not for everybody", Rule::Stays("a person wrote them")),
        place("private/adopted", "what there was before a change", Rule::Stays("it is what takes a change back")),
    ]
};

/// Whose this is, by its path from the folder of the lab. A file that was turned over (`x.old.log`, `x.….jsonl`) or put
/// away (`x.jsonl.age`) is of the one that it was.
pub fn of(path: &str) -> Option<&'static Place> {
    PLACES.iter().find(|place| {
        if let Some(rest) = path.strip_prefix(place.path)
            && (rest.is_empty() || rest.starts_with('/') || place.path.ends_with('-'))
        {
            return true;
        }
        // What SQLite has next to its file, too.
        let Some((stem, ending)) = place.path.rsplit_once('.') else { return false };
        let rest = path.strip_prefix(stem).filter(|rest| rest.starts_with('.') && !rest.contains('/'));
        rest.is_some_and(|rest| {
            rest.strip_suffix(".age").unwrap_or(rest).rsplit('.').next().and_then(|end| end.split('-').next())
                == Some(ending)
        })
    })
}

/// Says that somebody writes here, for as long as this file or folder is open, also in a program that inherits it. A disk
/// that knows no locks is no reason to write nothing: there nobody can take it away either.
pub fn hold(what: impl AsFd) {
    let _ = flock(what, FlockOperation::LockShared);
}

/// Whether nobody holds it. Then it is ours until it is closed, and whoever wants to write waits.
pub fn free(what: impl AsFd) -> Io<bool> {
    match flock(what, FlockOperation::NonBlockingLockExclusive) {
        Ok(()) => Ok(true),
        Err(rustix::io::Errno::WOULDBLOCK) => Ok(false),
        Err(problem) => Err(problem.into()),
    }
}

/// Whether this is still the file with that name. While we waited, somebody can have taken it away or turned it over.
fn is_still(path: &Path, ours: &Metadata) -> bool {
    std::fs::metadata(path).is_ok_and(|there| (there.dev(), there.ino()) == (ours.dev(), ours.ino()))
}

/// Opens a file to add to it and holds it, or makes it, only for its owner.
pub fn append(path: &Path) -> Io<File> {
    let mut tries = 0;
    loop {
        let file = OpenOptions::new().create(true).append(true).mode(0o600).open(path)?;
        hold(&file);
        tries += 1;
        // If not, nobody would find what we write.
        if is_still(path, &file.metadata()?) || tries == 5 {
            return Ok(file);
        }
    }
}

/// Opens a log to add to it, as [`append`]. One that has more than 16 MiB or began more than a day ago gets the name
/// `x.old.log` first, instead of the one that had it: so what nobody could date has an end too. If somebody still writes
/// to it, it waits for the next time: the second one from now would leave them without a name for what they write.
pub fn log(path: &Path) -> Io<File> {
    let day = Duration::from_secs(24 * 3600);
    if let Ok(there) = File::open(path)
        && let Ok(about) = there.metadata()
        // Not every disk knows when a file began.
        && (about.len() > 16 << 20 || about.created().is_ok_and(|at| at.elapsed().is_ok_and(|age| age > day)))
        // It is ours until the end of this, so nobody deletes the new one in place of it.
        && free(&there).unwrap_or(false)
        // Whoever did this just before us has a new one already, and it would take the place of the old one.
        && is_still(path, &about)
    {
        std::fs::rename(path, path.with_extension("old.log"))?;
    }
    append(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn a_file_that_was_turned_over_is_of_whom_it_was() {
        for (path, whose) in [
            ("data/logs/x.log", Some("data/logs")),
            ("data/resources.old.log", Some("data/resources.log")),
            ("data/resources.old.jsonl", Some("data/resources.jsonl")),
            ("data/telemetry.r-1.jsonl.age", Some("data/telemetry.jsonl")),
            ("data/lab.db-wal", Some("data/lab.db")),
            ("data/logs-of-mine", None),
            ("data/telemetry.txt", None),
            ("data/runs.txt", None),
        ] {
            assert_eq!(of(path).map(|place| place.path), whose, "{path}");
        }
    }

    #[test]
    fn whoever_writes_holds_it_and_finds_it_again() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("x.log");
        let mut writes = append(&path).unwrap();
        let looks = File::open(&path).unwrap();
        assert!(!free(&looks).unwrap());
        let also = append(&path).unwrap();
        writes.write_all(b"one\n").unwrap();
        drop(writes);
        assert!(!free(&looks).unwrap());
        drop(also);
        assert!(free(&looks).unwrap());

        // Somebody who comes while it is taken away waits, and does not write in what is gone.
        std::thread::scope(|scope| {
            let late = scope.spawn(|| append(&path).unwrap().write_all(b"two\n").unwrap());
            std::fs::remove_file(&path).unwrap();
            drop(looks);
            late.join().unwrap();
        });
        assert_eq!(std::fs::read(&path).unwrap(), b"two\n");
    }

    #[test]
    fn a_log_is_turned_over_when_nobody_writes_to_it() {
        let folder = tempfile::tempdir().unwrap();
        let (path, old) = (folder.path().join("x.log"), folder.path().join("x.old.log"));
        let writes = log(&path).unwrap();
        writes.set_len(17 << 20).unwrap();
        let also = log(&path).unwrap();
        assert!(!old.exists() && also.metadata().unwrap().len() == 17 << 20);
        drop((writes, also));
        assert_eq!(log(&path).unwrap().metadata().unwrap().len(), 0);
        assert_eq!(std::fs::metadata(&old).unwrap().len(), 17 << 20);
    }

    #[test]
    fn two_who_begin_at_once_lose_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let (path, old) = (folder.path().join("x.log"), folder.path().join("x.old.log"));
        for round in 1..=200 {
            let size = (16 << 20) + round;
            File::create(&path).unwrap().set_len(size).unwrap();
            let all = std::sync::Barrier::new(8);
            std::thread::scope(|scope| {
                for _ in 0..8 {
                    scope.spawn(|| {
                        all.wait();
                        log(&path).unwrap();
                    });
                }
            });
            assert_eq!(std::fs::metadata(&old).unwrap().len(), size);
        }
    }

    /// Everything that the source of a program names in `data/` or `private/`, or a line that nobody can read.
    fn named(text: &str) -> Vec<Result<String, String>> {
        let text = text.split("#[cfg(test)]\nmod tests").next().unwrap_or_default();
        let whole: String = text.lines().filter(|line| !line.trim_start().starts_with("//")).collect();
        let whole: String = whole.split_whitespace().collect();
        let word = |rest: &str| rest.split_once('"').map(|(word, _)| word.to_owned());
        let mut all = Vec::new();
        for (from, folder) in [
            (".data().join(", "data"),
            (".private().join(", "private"),
            ("enter(\"data\")?.enter(", "data"),
            ("enter(\"private\")?.enter(", "private"),
            ("enter_or_make(\"data\",0o700)?.enter_or_make(", "data"),
            ("enter_or_make(\"private\",0o700)?.enter_or_make(", "private"),
            ("of_the_lab(&lab,\"data\",", "data"),
            ("of_the_lab(&lab,\"private\",", "private"),
        ] {
            for (at, _) in whole.match_indices(from) {
                let rest = &whole[at + from.len()..];
                let name = rest.strip_prefix('"').or_else(|| rest.strip_prefix("format!(\"")).and_then(word);
                match name {
                    Some(name) => all.push(Ok(format!("{folder}/{name}"))),
                    None => all.push(Err(whole[at..].chars().take(80).collect())),
                }
            }
        }
        all
    }

    #[test]
    fn every_place_that_a_program_writes_has_an_end_or_a_reason() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let (mut folders, mut seen) = (vec![crates.to_owned()], std::collections::BTreeSet::new());
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                let inside = path.strip_prefix(crates).unwrap();
                if path.is_dir() && inside.components().nth(1).is_none_or(|part| part.as_os_str() == "src") {
                    folders.push(path);
                } else if path.extension().is_some_and(|end| end == "rs") {
                    for one in named(&std::fs::read_to_string(&path).unwrap()) {
                        match one {
                            Ok(name) => {
                                let place = of(&name).unwrap_or_else(|| {
                                    panic!("{}: `{name}` is not in lab_core::kept::PLACES", inside.display())
                                });
                                seen.insert(place.path);
                            }
                            // The database, by each of its names.
                            Err(text) if text.starts_with(".data().join(name)") => {}
                            Err(text) => panic!("{}: which place is this? {text}", inside.display()),
                        }
                    }
                }
            }
        }
        // The search would find nothing if somebody wrote these in another way.
        for place in PLACES {
            assert!(seen.contains(place.path), "nobody writes {}, or this test does not see it", place.path);
        }
    }
}
