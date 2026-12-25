//! The checks that decide whether the work is done.
//!
//! The files that nobody was shown go into the copy just before the check that wants them, and only then: whoever
//! worked there has ended by now. Whatever has the same name is replaced, and if it is not as it was at the beginning,
//! that is written down. It is how somebody would pass by changing a test, and it does not work.

use crate::copy::{Copy, command, files_in, hidden_files, open_log};
use crate::files::{self, fingerprint};
use crate::program::{self, How};
use crate::stop::Stop;
use anyhow::{Context, Result};
use lab_core::clock::{Clock, Stamp, SystemClock};
use lab_core::task::{Check, Task};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// What a check said.
#[derive(Debug, Clone, Serialize)]
pub struct Verdict {
    /// The name of the check.
    pub check: String,
    /// Whether the work passes it.
    pub passed: bool,
    /// How its program ended. Nothing if there was no program to start, and then `problem` says why.
    pub how: Option<How>,
    /// Why nobody can know what it says: its program is not there.
    pub problem: Option<String>,
    /// Whether failing it blocks by itself.
    pub critical: bool,
    /// How long it took.
    pub took_ms: f64,
    /// Where what it wrote is.
    #[serde(skip)]
    pub said: PathBuf,
    /// The places of hidden files that were not as at the beginning, and are now as they should.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub replaced: Vec<PathBuf>,
}

/// Something that happens while the work is checked, for whoever writes it down.
#[derive(Debug, Clone, Copy)]
pub enum Moment<'a> {
    /// A check begins.
    Begins(&'a Check),
    /// It has ended.
    Ends(&'a Check, &'a Verdict),
}

/// Where and how the work is checked.
#[derive(Debug)]
pub struct Place<'a> {
    /// The folder to check. It is the one where somebody worked, or a copy of it.
    pub work: &'a Path,
    /// What was there at the beginning in the places of the hidden files.
    pub before: &'a BTreeMap<PathBuf, Option<String>>,
    /// More variables for the checks.
    pub env: &'a BTreeMap<String, String>,
    /// Where to leave what they write: a file for each check, with this before its name.
    pub said: &'a Path,
    /// What the names of those files begin with.
    pub prefix: &'a str,
    /// Where to put what is replaced, so that [`put_back`] finds it. Nothing: it goes.
    pub aside: Option<&'a Path>,
}

impl<'a> Place<'a> {
    /// Right where somebody worked.
    pub fn of(copy: &'a Copy, env: &'a BTreeMap<String, String>, said: &'a Path, prefix: &'a str) -> Self {
        Self { work: &copy.work, before: &copy.before, env, said, prefix, aside: None }
    }
}

/// Runs all the checks, one after another, also after one that fails, so that whoever reads knows everything. If `until`
/// comes, the one that runs and those that are left fail for want of time.
pub fn verify(
    task: &Task,
    place: &Place<'_>,
    until: Option<Instant>,
    stop: &Stop,
    mut tell: impl FnMut(Stamp, Moment<'_>),
) -> Result<Vec<Verdict>> {
    let mut verdicts = Vec::with_capacity(task.checks.len());
    for (number, check) in task.checks.iter().enumerate() {
        tell(SystemClock.now(), Moment::Begins(check));
        let began = Instant::now();
        let replaced = match &check.hidden {
            Some(hidden) => put_hidden(&task.folder.join(hidden), place)?,
            None => Vec::new(),
        };
        let said = place.said.join(format!("{}{:02}-{}.txt", place.prefix, number + 1, plain(&check.name)));
        let log = open_log(&said)?;
        let own = Duration::from_secs_f64(check.timeout_s);
        let limit = until.map_or(own, |until| own.min(until.saturating_duration_since(Instant::now())));
        let command = command(&check.command, place.work, &check.in_folder, place.env);
        let (how, problem, ended) = match program::run(command, log.try_clone()?, log, limit, stop) {
            Ok(ended) => (Some(ended.how), None, ended.ended),
            Err(problem) => {
                let program = check.command.first().map_or("", String::as_str);
                (None, Some(format!("`{program}` cannot be started: {problem}")), SystemClock.now())
            }
        };
        let verdict = Verdict {
            check: check.name.clone(),
            passed: how.as_ref().is_some_and(How::ok),
            how,
            problem,
            critical: check.critical,
            took_ms: began.elapsed().as_secs_f64() * 1e3,
            said,
            replaced,
        };
        tell(ended, Moment::Ends(check, &verdict));
        verdicts.push(verdict);
    }
    Ok(verdicts)
}

/// Puts the hidden files where they go, and says which places were not as at the beginning.
fn put_hidden(hidden: &Path, place: &Place<'_>) -> Result<Vec<PathBuf>> {
    let mut replaced = Vec::new();
    for path in files_in(hidden)? {
        let from = hidden.join(&path);
        let bytes = fs::read(&from).with_context(|| format!("{} cannot be read", from.display()))?;
        let target = place.work.join(&path);
        let now = fingerprint(&target);
        let ours = now.as_deref() == Some(lab_core::private::sha256(&bytes).as_str());
        let as_before = match place.before.get(&path) {
            Some(before) => *before == now && (now.is_some() || fs::symlink_metadata(&target).is_err()),
            None => true,
        };
        // Another check can have put the same file there before.
        if !as_before && !ours {
            replaced.push(path.clone());
        }
        if let Some(aside) = place.aside
            && !aside.join(&path).exists()
            && !ours
            && files::is_really_inside(place.work, &path)
        {
            let kept = aside.join(&path);
            fs::create_dir_all(kept.parent().unwrap_or(aside))?;
            fs::rename(&target, &kept).with_context(|| format!("{} cannot be put aside", target.display()))?;
        }
        files::put(place.work, &path, &bytes, fs::metadata(&from)?.permissions().mode())?;
    }
    Ok(replaced)
}

/// Takes out of the folder what the checks have brought since they `began`, their hidden files and what they compiled,
/// and puts back what was there before.
pub fn put_back(task: &Task, work: &Path, aside: &Path, began: SystemTime) -> Result<()> {
    take_newer_folders(work, began);
    for path in hidden_files(task)?.into_keys() {
        let kept = aside.join(&path);
        let target = work.join(&path);
        if fs::symlink_metadata(&kept).is_ok() {
            files::remove(&target)?;
            fs::create_dir_all(target.parent().unwrap_or(work))?;
            fs::rename(&kept, &target).with_context(|| format!("{} cannot be put back", target.display()))?;
        } else if place_of_ours(task, &path, &target)? {
            files::remove(&target)?;
        }
    }
    Ok(())
}

/// Takes away each folder that is newer than this. A file alone stays, because whoever worked there can have made one
/// that a check wrote again. What nobody can read or take away stays too: that is no reason to lose a run.
fn take_newer_folders(work: &Path, than: SystemTime) {
    let mut folders = vec![work.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let Ok(is) = entry.metadata() else { continue };
            if !is.is_dir() || entry.file_name() == ".git" {
                continue;
            }
            if is.created().is_ok_and(|made| made > than) {
                let _ = files::remove(&entry.path());
            } else {
                folders.push(entry.path());
            }
        }
    }
}

/// Whether what is there now is one of the hidden files, and nobody had it before.
fn place_of_ours(task: &Task, path: &Path, target: &Path) -> Result<bool> {
    let now = fingerprint(target);
    let hidden = hidden_files(task)?.remove(path).unwrap_or_default();
    Ok(now.is_some() && hidden.iter().any(|from| fingerprint(from) == now))
}

/// A name that can be that of a file.
pub(crate) fn plain(name: &str) -> String {
    let good = |letter: char| if letter.is_ascii_alphanumeric() || "-_.".contains(letter) { letter } else { '-' };
    name.chars().map(good).take(80).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_checks_made_is_not_of_whoever_worked() {
        let work = tempfile::tempdir().unwrap();
        let at = |path: &str| work.path().join(path);
        fs::create_dir_all(at("checks/src")).unwrap();
        fs::create_dir(at(".git")).unwrap();
        // The clock of a file system can be some milliseconds late.
        let pause = || std::thread::sleep(Duration::from_millis(50));
        pause();
        let began = SystemTime::now();
        pause();
        for folder in ["checks/target/debug", "built", ".git/objects"] {
            fs::create_dir_all(at(folder)).unwrap();
        }
        fs::write(at("checks/target/debug/it"), "").unwrap();
        fs::write(at("checks/src/lock"), "").unwrap();
        take_newer_folders(work.path(), began);
        assert!(!at("checks/target").exists() && !at("built").exists());
        assert!(at("checks/src/lock").exists() && at(".git/objects").exists());
    }
}
