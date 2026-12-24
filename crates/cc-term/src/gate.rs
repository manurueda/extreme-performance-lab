//! How programs in many windows begin the same thing at the same moment.
//!
//! They have a folder of ours in common. Each one says there that it has arrived at a step, and whoever started them
//! opens the step when all are there. To open it is to write down a moment that has not come yet, by the monotonic clock,
//! that is the same for all programs of a machine. So nobody begins sooner because it was told sooner.

use crate::signals;
use lab_core::clock::{Clock, SystemClock};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How often somebody who waits looks. They can be a hundred, and looking takes processor from what is measured.
const EVERY: Duration = Duration::from_millis(10);

/// The folder where they meet.
#[derive(Debug, Clone)]
pub struct Gate(PathBuf);

/// Now, by the clock that all programs of this machine share, in nanoseconds.
pub(crate) fn now_ns() -> u64 {
    SystemClock.now().mono_ns
}

/// Writes a small file that whoever looks finds whole or not at all. Nobody waits for the disk.
pub(crate) fn tell(path: &Path, text: &str) -> io::Result<()> {
    let mut fresh = path.as_os_str().to_owned();
    fresh.push(".new");
    std::fs::write(&fresh, text)?;
    std::fs::rename(&fresh, path)
}

impl Gate {
    /// They meet in this folder, that is there already.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self(folder.into())
    }

    fn arrival(&self, step: &str, who: usize) -> PathBuf {
        self.0.join(format!("{step}.{who}.here"))
    }

    fn opening(&self, step: &str) -> PathBuf {
        self.0.join(format!("{step}.open"))
    }

    /// Says that this one is there, and when it came.
    pub fn arrive(&self, step: &str, who: usize) -> io::Result<()> {
        tell(&self.arrival(step, who), &now_ns().to_string())
    }

    /// When each of the first `count` came to this step, those that have.
    pub fn arrivals(&self, step: &str, count: usize) -> Vec<u64> {
        (0..count).filter_map(|who| read_number(&self.arrival(step, who))).collect()
    }

    /// Opens a step this long from now, and gives the moment.
    pub fn open(&self, step: &str, from_now: Duration) -> io::Result<u64> {
        let when = now_ns().saturating_add(u64::try_from(from_now.as_nanos()).unwrap_or(u64::MAX));
        tell(&self.opening(step), &when.to_string()).map(|()| when)
    }

    /// Whether somebody has opened it, also if its moment has not come yet.
    pub fn is_open(&self, step: &str) -> bool {
        self.opening(step).exists()
    }

    /// Waits until the step is open and its moment has come. It is an error if that takes too long, if somebody asks us to
    /// end, or if the folder goes away, because then whoever started us has ended.
    pub fn wait(&self, step: &str, limit: Duration) -> io::Result<()> {
        let end = Instant::now() + limit;
        loop {
            if let Some(when) = read_number(&self.opening(step)) {
                return pause(Duration::from_nanos(when.saturating_sub(now_ns())).min(limit));
            }
            if !self.0.is_dir() {
                return Err(io::Error::new(io::ErrorKind::NotFound, "whoever started this has gone"));
            }
            if Instant::now() >= end {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "nobody said when to begin"));
            }
            pause(EVERY)?;
        }
    }

    /// Waits until so many have arrived, and gives when each one did. If `is_lost` says why they are not going to, or the
    /// time is over, that is the error.
    pub fn everybody(
        &self,
        step: &str,
        count: usize,
        limit: Duration,
        is_lost: &mut dyn FnMut() -> Option<String>,
    ) -> io::Result<Vec<u64>> {
        let end = Instant::now() + limit;
        loop {
            let there = self.arrivals(step, count);
            if there.len() == count {
                return Ok(there);
            }
            if let Some(why) = is_lost() {
                return Err(io::Error::other(why));
            }
            if Instant::now() >= end {
                let (there, limit) = (there.len(), limit.as_secs());
                let why = format!("only {there} of {count} windows got to {step:?} in {limit} s");
                return Err(io::Error::new(io::ErrorKind::TimedOut, why));
            }
            pause(EVERY)?;
        }
    }
}

fn pause(time: Duration) -> io::Result<()> {
    if signals::pause(time) {
        Ok(())
    } else {
        Err(io::Error::new(io::ErrorKind::Interrupted, "somebody asked us to end"))
    }
}

fn read_number(path: &Path) -> Option<u64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Duration = Duration::from_secs(20);

    #[test]
    fn nobody_begins_before_all_are_there_nor_before_the_moment() {
        let folder = tempfile::tempdir().unwrap();
        let gate = Gate::new(folder.path());
        std::thread::scope(|scope| {
            let all: Vec<_> = (0..8)
                .map(|who| {
                    let gate = gate.clone();
                    scope.spawn(move || {
                        gate.arrive("write", who).unwrap();
                        let came = now_ns();
                        gate.wait("write", LONG).unwrap();
                        (came, now_ns())
                    })
                })
                .collect();
            let there = gate.everybody("write", 8, LONG, &mut || None).unwrap();
            assert!(!gate.is_open("write"));
            let moment = gate.open("write", Duration::from_millis(100)).unwrap();
            assert!(there.iter().all(|came| *came < moment));
            for one in all {
                let (came, began) = one.join().unwrap();
                assert!(came < moment && began >= moment, "{came} {moment} {began}");
            }
        });
    }

    #[test]
    fn whoever_does_not_come_is_not_waited_for_for_ever() {
        let folder = tempfile::tempdir().unwrap();
        let gate = Gate::new(folder.path());
        gate.arrive("ready", 0).unwrap();
        // One that nobody expects does not count for another one, and neither does a file with something else in it.
        gate.arrive("ready", 7).unwrap();
        std::fs::write(folder.path().join("ready.1.here"), "soon").unwrap();
        let problem = gate.everybody("ready", 2, Duration::from_millis(30), &mut || None).unwrap_err();
        assert!(problem.to_string().contains("only 1 of 2"), "{problem}");
        let problem = gate.everybody("ready", 2, LONG, &mut || Some("it has ended".into())).unwrap_err();
        assert_eq!(problem.to_string(), "it has ended");
        assert_eq!(gate.wait("ready", Duration::from_millis(30)).unwrap_err().kind(), io::ErrorKind::TimedOut);
        drop(folder);
        assert_eq!(gate.wait("ready", LONG).unwrap_err().kind(), io::ErrorKind::NotFound);
    }
}
