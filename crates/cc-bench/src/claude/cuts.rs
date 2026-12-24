//! Claude Code killed in the middle of its task, when a file of the copy has so many lines, and started again.
//!
//! The moment is one of the work and not of the clock, so it is the same in a run that is slow and in one that is fast.
//! Everybody who is compared is watched in the same way, also the arms that nobody cuts.

use crate::files;
use lab_core::experiment::CutAt;
use lab_core::{Observed, Stamp};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How often somebody looks at the files. No cut and no recovery is known better than this.
pub(crate) const LOOK: Duration = Duration::from_millis(20);
/// What each cut was, in the folder of the run.
pub(crate) const CUTS: &str = "cuts.jsonl";
/// Of a file that is larger, only so much is read.
const LARGEST: u64 = 64 << 20;

/// What Claude Code gets when it goes on. With all of it: nobody knows how much of it the session had when it was
/// stopped.
pub(crate) fn go_on(whole: &str) -> String {
    format!(
        "This program was stopped and started again. Go on with this piece of work, that you may have begun, until it \
         is done.\n\n{whole}"
    )
}

/// One of the cuts of an arm, and what came of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cut {
    /// Which file says when.
    pub file: PathBuf,
    /// How many lines it had to have.
    pub lines: u64,
    /// How many it had when Claude Code was killed. Nothing if that never happened.
    pub had: Option<u64>,
    /// When that was, since t0.
    pub at_ms: Option<f64>,
    /// From when Claude Code was started again until the file had another line.
    pub recovery_ms: Option<f64>,
}

/// A file that only grows, or should.
#[derive(Debug)]
struct Watched {
    file: PathBuf,
    lines: u64,
    size: u64,
    /// What it was like when we read it.
    read: Option<(u64, u64, SystemTime)>,
    shorter: Option<String>,
}

impl Watched {
    fn look(&mut self, work: &Path) {
        let is = std::fs::symlink_metadata(work.join(&self.file)).ok();
        let now = is.and_then(|is| Some((is.ino(), is.len(), is.modified().ok()?)));
        if now == self.read {
            return;
        }
        let bytes = files::read_inside(work, &self.file, LARGEST).unwrap_or_default();
        self.read = now;
        let (size, lines) = (bytes.len() as u64, bytes.iter().filter(|byte| **byte == b'\n').count() as u64);
        if (lines < self.lines || size < self.size) && self.shorter.is_none() {
            self.shorter = Some(format!(
                "{} got shorter while Claude Code worked: it had {} lines ({} bytes) and then {lines} ({size} bytes), \
                 and it may only grow",
                self.file.display(),
                self.lines,
                self.size
            ));
        }
        (self.size, self.lines) = (size, lines);
    }
}

/// When it was cut, and when it had gone on.
#[derive(Debug, Clone)]
struct Came {
    had: u64,
    at: Stamp,
    /// How many lines there were when the next process was about to start, and when there was one more.
    again: Option<(u64, Option<Stamp>)>,
    recovery_ms: Option<f64>,
}

/// Looks at the files of one run.
#[derive(Debug)]
pub(crate) struct Watch {
    work: PathBuf,
    files: Vec<Watched>,
    cuts: Vec<CutAt>,
    came: Vec<Came>,
}

impl Watch {
    /// The files that some arm names, and the cuts of this one. The error is that a cut is of the beginning.
    pub fn new(work: &Path, files: &BTreeSet<&PathBuf>, cuts: &[CutAt]) -> Result<Self, String> {
        let file = |file: &&PathBuf| Watched { file: (*file).clone(), lines: 0, size: 0, read: None, shorter: None };
        let files = files.iter().map(file).collect();
        let mut watch = Self { work: work.to_owned(), files, cuts: cuts.to_vec(), came: Vec::new() };
        watch.look();
        match watch.cuts.iter().find(|cut| watch.lines(&cut.file) >= cut.lines) {
            Some(cut) => Err(format!(
                "{} has {} lines before anybody works, so nobody can cut at {}",
                cut.file.display(),
                watch.lines(&cut.file),
                cut.lines
            )),
            None => Ok(watch),
        }
    }

    fn lines(&self, file: &Path) -> u64 {
        self.files.iter().find(|one| one.file == file).map_or(0, |one| one.lines)
    }

    /// Reads what has changed.
    pub fn look(&mut self) {
        self.files.iter_mut().for_each(|file| file.look(&self.work));
        let Some(file) = self.came.len().checked_sub(1).map(|last| self.cuts[last].file.clone()) else { return };
        let lines = self.lines(&file);
        if let Some((before, seen @ None)) = self.came.last_mut().and_then(|last| last.again.as_mut())
            && lines > *before
        {
            *seen = Some(lab_core::Clock::now(&lab_core::SystemClock));
        }
    }

    /// Whether it is time for the next cut.
    pub fn is_due(&self) -> bool {
        self.cuts.get(self.came.len()).is_some_and(|cut| self.lines(&cut.file) >= cut.lines)
    }

    /// Claude Code was killed now.
    pub fn cut(&mut self, at: Stamp) {
        if let Some(cut) = self.cuts.get(self.came.len()) {
            let had = self.lines(&cut.file);
            self.came.push(Came { had, at, again: None, recovery_ms: None });
        }
    }

    /// It had finished before that, so it was no cut.
    pub fn was_no_cut(&mut self) {
        self.came.pop();
    }

    /// Another process is about to start.
    pub fn again(&mut self) {
        self.look();
        let Some(last) = self.came.len().checked_sub(1) else { return };
        let lines = self.lines(&self.cuts[last].file);
        // One that did not find its session has not gone on yet.
        self.came[last].again = Some((lines, None));
    }

    /// The process that goes on after the cut with this number, from 1, was started at this moment.
    pub fn started(&mut self, number: usize, at: Stamp) {
        let Some(came) = number.checked_sub(1).and_then(|place| self.came.get_mut(place)) else { return };
        if let Some((_, Some(seen))) = came.again {
            came.recovery_ms = Some(seen.since(at).as_secs_f64() * 1e3);
        }
    }

    /// When the last cut was.
    pub fn last(&self) -> Option<Stamp> {
        self.came.last().map(|came| came.at)
    }

    /// How many cuts there were.
    pub fn cuts(&self) -> usize {
        self.came.len()
    }

    /// Why the run cannot be compared.
    pub fn problems(&self) -> Vec<String> {
        self.files.iter().filter_map(|file| file.shorter.clone()).collect()
    }

    /// Those that never came, in words.
    pub fn missed(&self) -> Vec<String> {
        let say = |cut: &CutAt| {
            format!(
                "the cut at {} lines of {} never came: there were {} when Claude Code had finished",
                cut.lines,
                cut.file.display(),
                self.lines(&cut.file)
            )
        };
        self.cuts.iter().skip(self.came.len()).map(say).collect()
    }

    /// All of them, for the folder of the run.
    pub fn all(&self, prompted: Stamp) -> Vec<Cut> {
        let one = |(place, cut): (usize, &CutAt)| {
            let came = self.came.get(place);
            Cut {
                file: cut.file.clone(),
                lines: cut.lines,
                had: came.map(|came| came.had),
                at_ms: came.map(|came| came.at.since(prompted).as_secs_f64() * 1e3),
                recovery_ms: came.and_then(|came| came.recovery_ms),
            }
        };
        self.cuts.iter().enumerate().map(one).collect()
    }

    /// What goes into the record: in every arm how many cuts there were, and in one that has some the rest too.
    pub fn metrics(&self) -> Vec<(&'static str, Observed<f64>)> {
        let mut all = vec![("cuts", Observed::Known(self.came.len() as f64))];
        if self.cuts.is_empty() {
            return all;
        }
        all.push(("cuts_missed", Observed::Known((self.cuts.len() - self.came.len()) as f64)));
        let took: Vec<f64> = self.came.iter().filter_map(|came| came.recovery_ms).collect();
        let why = if self.came.is_empty() { "nobody cut it" } else { "there was no new line after a cut" };
        all.push(("recovery_ms_p50", Observed::from_option(lab_stats::median(&took), why)));
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::clock::{Clock, ManualClock};

    fn at(lines: u64) -> CutAt {
        CutAt { file: "shop/ledger.log".into(), lines }
    }

    fn write(work: &Path, lines: usize) {
        std::fs::create_dir_all(work.join("shop")).unwrap();
        std::fs::write(work.join("shop/ledger.log"), "a line\n".repeat(lines)).unwrap();
    }

    fn watch(work: &Path, cuts: &[CutAt]) -> Result<Watch, String> {
        Watch::new(work, &[&PathBuf::from("shop/ledger.log")].into(), cuts)
    }

    #[test]
    fn a_cut_comes_with_its_line_and_the_next_one_with_its_own() {
        let folder = tempfile::tempdir().unwrap();
        let work = folder.path();
        let mut watch = watch(work, &[at(2), at(4), at(9)]).unwrap();
        let clock = ManualClock::new();
        assert!(!watch.is_due());
        // Half a line is none.
        write(work, 1);
        std::fs::write(work.join("shop/ledger.log"), "one\ntwo").unwrap();
        watch.look();
        assert!(!watch.is_due());
        std::fs::write(work.join("shop/ledger.log"), "one\ntwo\nthree\n").unwrap();
        watch.look();
        assert!(watch.is_due());
        watch.cut(clock.now());
        assert!(!watch.is_due());
        // Nothing new after it goes on, and then something.
        watch.again();
        watch.look();
        let started = lab_core::SystemClock.now();
        watch.started(1, started);
        assert_eq!(watch.all(clock.now())[0].recovery_ms, None);
        write(work, 5);
        watch.look();
        watch.started(1, started);
        assert!(watch.is_due());
        assert!(watch.all(clock.now())[0].recovery_ms.unwrap() > 0.0);
        // It had finished just before the second one.
        watch.cut(clock.now());
        watch.was_no_cut();
        let all = watch.all(clock.now());
        assert_eq!(all.iter().map(|cut| cut.had).collect::<Vec<_>>(), [Some(3), None, None]);
        let missed = watch.missed();
        assert!(missed.len() == 2 && missed[1].contains("at 9 lines") && missed[1].contains("were 5"), "{missed:?}");
        let metrics = watch.metrics();
        assert_eq!((metrics[0].1.value(), metrics[1].1.value()), (Some(&1.0), Some(&2.0)));
        assert!(metrics[2].1.value().is_some() && watch.problems().is_empty());
    }

    #[test]
    fn a_file_that_gets_shorter_or_goes_is_said_once() {
        for gone in [false, true] {
            let folder = tempfile::tempdir().unwrap();
            let work = folder.path();
            let mut watch = watch(work, &[]).unwrap();
            write(work, 5);
            watch.look();
            if gone {
                std::fs::remove_file(work.join("shop/ledger.log")).unwrap();
            } else {
                write(work, 3);
            }
            watch.look();
            write(work, 9);
            watch.look();
            let problems = watch.problems();
            assert!(problems.len() == 1 && problems[0].contains("had 5 lines"), "{problems:?}");
            assert_eq!(watch.metrics(), [("cuts", Observed::Known(0.0))]);
        }
    }

    #[test]
    fn a_cut_that_is_there_at_the_beginning_is_none_and_a_link_is_no_file() {
        let folder = tempfile::tempdir().unwrap();
        let work = folder.path();
        write(work, 3);
        assert!(watch(work, &[at(3)]).unwrap_err().contains("3 lines before anybody works"));
        assert!(watch(work, &[at(4)]).is_ok());
        let other = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(work.join("shop"), other.path().join("shop")).unwrap();
        assert!(watch(other.path(), &[at(3)]).is_ok());
    }
}
