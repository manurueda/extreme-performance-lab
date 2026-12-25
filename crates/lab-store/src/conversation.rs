//! What somebody said to Claude Code and what it answered, which does not outlive its run.
//!
//! While a run goes on, its folder has the streams, the screens, what was written as an error and what the checks
//! printed. In all of that there can be prompts, answers and code. When the run has ended, whoever wrote its record sends
//! those files away: they are deleted or, if `lab.toml` has somebody in `encrypt_to`, they become `NAME.age`. The record
//! keeps the size and the SHA-256 of each one ([`RunRecord::gone`](lab_core::run::RunRecord::gone)).
//!
//! What stays is what a list here lets stay, so a new kind of file goes until somebody thinks about it.
//!
//! A program that is killed sends nothing away. [`sweep`] does it for the runs that nobody does any more, and it is for
//! whoever holds the lab ([`Lab::alone`]).

use crate::away::ENDING;
use crate::{EXPERIMENT, Error, RECORD, away, the_runs};
use lab_core::folder::{DEEPEST, Folder, Kind, Mark, take_away};
use lab_core::lab::Lab;
use lab_core::private::sha256_of;
use lab_core::{RunId, jsonl};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// While a run has this file, nothing in its folder goes. It says why, and goes itself when there is a record.
pub const STAYS: &str = "stays.txt";
/// What went before there was a record: a [`Gone`] on each line.
pub const GONE: &str = "gone.jsonl";
/// The state of a session of many hours, that says in which folder it goes on.
const SESSION: &str = "long.json";
/// How the names of our folders outside of the lab begin.
pub const SCRATCH: &str = "cc-bench-";
/// The lab that a run has for itself, in the folder of a session of many hours. The others have a folder apart.
pub const OWN_LAB: &str = "lab";

/// A file that went before the run had a record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gone {
    /// Its path, from the folder of the run.
    pub name: String,
    /// How large it was.
    pub bytes: u64,
    /// Its SHA-256.
    pub sha256: String,
}

/// Whether a file of a run where Claude Code took part stays when the run has ended: what our programs write with sizes,
/// fingerprints and numbers, the work that was delivered, which a blind review reads, and what is encrypted.
pub fn stays(file: &Path) -> bool {
    let Some(name) = file.to_str() else { return false };
    let has = |ending: &str| name.ends_with(ending);
    if has(ENDING) || name.contains('/') {
        return has(ENDING);
    }
    let numbers = has(".json") || has(".jsonl") && !has(".stream.jsonl");
    let work = has(".patch") && (name == "work.patch" || name.starts_with("work-"));
    numbers || work || name == "task.txt"
}

/// Sends these files of a folder away: deleted, or encrypted if the lab says for whom. Nothing of them stays as it was,
/// so what cannot be encrypted is deleted too. Says what went wrong.
pub fn send_away<'a>(lab: &Lab, folder: &Folder, files: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut problems = Vec::new();
    for file in files {
        let path = folder.path().join(file);
        let Ok((inside, name)) = folder.towards(Path::new(file), None) else { continue };
        if !matches!(inside.kind(&name), Ok(Some(_))) {
            continue;
        }
        if !lab.config.encrypt_to.is_empty() {
            match away::one(lab, &inside, &name) {
                Ok(_) => continue,
                Err(why) => {
                    problems.push(format!("{} could not be encrypted, so it was deleted: {why}", path.display()));
                }
            }
        }
        if let Err(why) = inside.remove(&name) {
            problems.push(format!("{} HAS THE CONVERSATION AND IS STILL THERE: {why}", path.display()));
        }
    }
    problems
}

/// What a program that was killed left there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Left {
    /// The files with the conversation, by their run, and how large each one is.
    pub runs: BTreeMap<RunId, BTreeMap<String, u64>>,
    /// Folders outside of the lab, with the copy of a task and what Claude Code had written about its sessions.
    pub scratches: Vec<PathBuf>,
    /// What went wrong. The rest was done.
    pub problems: Vec<String>,
}

impl Left {
    /// How many files of runs.
    pub fn files(&self) -> usize {
        self.runs.values().map(BTreeMap::len).sum()
    }

    /// Whether there is nothing to say.
    pub fn is_empty(&self) -> bool {
        self.runs.is_empty() && self.scratches.is_empty() && self.problems.is_empty()
    }
}

/// What [`sweep`] would send away now. It changes nothing.
pub fn left(lab: &Lab) -> Result<Left, Error> {
    look(lab, false)
}

/// Sends away what killed programs left. Only for whoever holds the lab, because somebody who runs needs those files.
pub fn sweep(lab: &Lab) -> Result<Left, Error> {
    look(lab, true)
}

fn look(lab: &Lab, sends: bool) -> Result<Left, Error> {
    let mut found = Left::default();
    // Where sessions go on that somebody stopped. If one cannot be read, nobody knows whose the folders are.
    let mut needed = Some(BTreeSet::new());
    if let Some(runs) = the_runs(lab)? {
        for (name, kind) in runs.entries().map_err(|source| lab_core::Error::file(runs.path(), source))? {
            let Some(name) = name.to_str().filter(|_| kind == Kind::Folder) else { continue };
            let path = runs.path().join(name);
            let folder = match runs.enter(name) {
                Ok(folder) => folder,
                Err(why) => {
                    needed = None;
                    found.problems.push(format!("{}: {why}", path.display()));
                    continue;
                }
            };
            match one(lab, &folder, sends, &mut needed, &mut found.problems) {
                Ok(files) if files.is_empty() => {}
                Ok(files) => _ = found.runs.insert(RunId::from(name), files),
                Err(why) => found.problems.push(format!("{}: {why}", path.display())),
            }
        }
    }
    scratches(lab, sends, needed.as_ref(), &mut found)?;
    Ok(found)
}

/// The files of one run that have to go, or that went.
fn one(
    lab: &Lab,
    folder: &Folder,
    sends: bool,
    needed: &mut Option<BTreeSet<PathBuf>>,
    problems: &mut Vec<String>,
) -> Result<BTreeMap<String, u64>, Error> {
    let failed = |source| Error::from(lab_core::Error::file(folder.path(), source));
    let has = |name: &str| Ok::<_, Error>(folder.kind(name).map_err(failed)? == Some(Kind::File));
    let mut files = BTreeMap::new();
    let ended = has(RECORD)?;
    if ended {
        // Its record says already what went, and nobody writes a record again.
        for (name, bytes) in crate::import::record(folder)?.gone {
            let there = folder.towards(Path::new(&name), None).and_then(|(inside, name)| inside.kind(name));
            if matches!(there, Ok(Some(_))) {
                files.insert(name, bytes);
            }
        }
    } else {
        if has(SESSION)? {
            match (place(folder), needed.as_mut()) {
                (Ok(place), Some(all)) => _ = all.insert(place),
                (Ok(_), None) => {}
                (Err(why), _) => {
                    *needed = None;
                    problems.push(format!("{}: {why}", folder.path().join(SESSION).display()));
                }
            }
        }
        // Other programs have runs too, and those have nothing of this.
        if !has(EXPERIMENT)? || has(STAYS)? {
            return Ok(files);
        }
        walk(folder, Path::new(""), &mut files, DEEPEST).map_err(failed)?;
    }
    // Somebody wants to look at all of it.
    if lab.config.keep.conversation {
        return Ok(BTreeMap::new());
    }
    if !sends || files.is_empty() {
        return Ok(files);
    }
    if !ended {
        if !matches!(folder.kind(GONE).map_err(failed)?, None | Some(Kind::File)) {
            return Err(failed(std::io::Error::other(format!("{GONE} is not a file"))));
        }
        let mut list = jsonl::Writer::open(folder.path().join(GONE))?;
        for (name, bytes) in &files {
            let read = folder.towards(Path::new(name), None).and_then(|(inside, last)| inside.read(last));
            let sha256 = read.and_then(|mut file| sha256_of(&mut file)).map_err(failed)?;
            list.write(&Gone { name: name.clone(), bytes: *bytes, sha256 })?;
        }
    }
    problems.extend(send_away(lab, folder, files.keys().map(String::as_str)));
    Ok(files)
}

/// Where a session goes on.
fn place(folder: &Folder) -> std::io::Result<PathBuf> {
    let state: serde_json::Value = serde_json::from_reader(std::io::BufReader::new(folder.read(SESSION)?))?;
    let place = state["place"].as_str().ok_or_else(|| std::io::Error::other(format!("{SESSION} has no place")))?;
    Ok(PathBuf::from(place))
}

/// Every file that does not stay, with its size.
fn walk(folder: &Folder, at: &Path, all: &mut BTreeMap<String, u64>, deeper: usize) -> std::io::Result<()> {
    for (name, kind) in folder.entries()? {
        let path = at.join(&name);
        match kind {
            Kind::Folder if deeper == 0 => return Err(std::io::Error::other("it is too deep")),
            Kind::Folder => walk(&folder.enter(&name)?, &path, all, deeper - 1)?,
            Kind::File if !stays(&path) => {
                let bytes = Mark::of(&folder.read(&name)?)?.bytes;
                all.insert(path.to_string_lossy().into_owned(), bytes);
            }
            Kind::File | Kind::Link | Kind::Other => {}
        }
    }
    Ok(())
}

/// Whether it is a folder of ours that is there. Whatever somebody writes in the list, only these go.
pub fn is_scratch(path: &Path) -> bool {
    let ours = path.file_name().and_then(OsStr::to_str).is_some_and(|name| name.starts_with(SCRATCH));
    ours && path.is_absolute() && std::fs::symlink_metadata(path).is_ok_and(|is| is.is_dir())
}

/// If such a folder is a lab, or has one, their folders for sockets, which are somewhere else.
pub fn sockets_of(scratch: &Path) -> [PathBuf; 2] {
    [scratch.to_owned(), scratch.join(OWN_LAB)].map(|lab| lab_core::lab::sockets_of(&lab))
}

/// The folders outside of the lab that runs made and nobody needs.
fn scratches(lab: &Lab, sends: bool, needed: Option<&BTreeSet<PathBuf>>, found: &mut Left) -> Result<(), Error> {
    let (list, Some(needed)) = (lab.scratches(), needed) else { return Ok(()) };
    if !list.is_file() {
        return Ok(());
    }
    let mut stay = Vec::new();
    for path in jsonl::read_all::<PathBuf>(&list)?.0.into_iter().collect::<BTreeSet<_>>() {
        if !is_scratch(&path) {
            continue;
        }
        if needed.contains(&path) {
            stay.push(path);
            continue;
        }
        let sockets = sockets_of(&path);
        let goes = || sockets.iter().chain([&path]).try_for_each(|folder| take_away(folder));
        if sends && let Err(why) = goes() {
            found.problems.push(format!("{} cannot be taken away: {why}", path.display()));
            stay.push(path);
            continue;
        }
        found.scratches.push(path);
    }
    if sends {
        let mut text = Vec::new();
        for path in &stay {
            serde_json::to_writer(&mut text, path).map_err(|why| lab_core::Error::content(&list, why))?;
            text.push(b'\n');
        }
        jsonl::replace(&list, &text)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_nobody_thought_about_does_not_stay() {
        for name in [
            "events.jsonl",
            "sim.jsonl",
            "net.jsonl",
            "experiment.json",
            "long.json",
            "task.txt",
            "work.patch",
            "work-web.patch",
            "claude.stream.jsonl.age",
            "gone.jsonl",
        ] {
            assert!(stays(Path::new(name)), "{name}");
        }
        for name in [
            "claude.stream.jsonl",
            "before-01.stream.jsonl",
            "claude.screen.bin",
            "claude.stderr.txt",
            "setup.txt",
            "check-1-tests.txt",
            "in/run.json",
            "piece-0001.patch",
            "stdout.txt",
            "network.patch",
            "new",
            "in/events.jsonl",
        ] {
            assert!(!stays(Path::new(name)), "{name}");
        }
    }
}
