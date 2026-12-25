//! The same program many times at once, and more and more of them, until the machine has enough.
//!
//! It is synthetic load. It says how many programs like this one the machine takes, and nothing about the agents of
//! Claude Code: those are not programs, and Claude decides how many there are.

use crate::command::{Place, measure_until, outcome};
use crate::copy::open_log;
use crate::stop::Stop;
use anyhow::Result;
use cc_host::Sampler;
use lab_core::event::{HostSample, Pressure, Thermal};
use lab_core::measure::{Measure, Unit};
use lab_core::run::Outcome;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// How long each level goes on, for whoever ends sooner to begin again. Less if its time is less.
const LEVEL: Duration = Duration::from_secs(3);
/// The most times that one level starts the program.
const MOST_STARTS: u32 = 100_000;
/// How much more has to get done for a higher level to be worth it.
const WORTH: f64 = 1.05;
/// How many levels in a row have to bring nothing before we say that the machine has enough.
const LEVELS_FOR_NOTHING: usize = 2;

/// What a level did.
#[derive(Debug)]
pub struct Level {
    /// How it ended. Accepted: some programs ended well, and less than half of them failed.
    pub outcome: Outcome,
    /// Its numbers.
    pub measure: Measure,
    /// How many programs ended well in each second.
    pub per_s: f64,
    /// How the machine was at the end.
    pub machine: HostSample,
}

/// So many copies of a program at once. Each one that ends begins again until the level has had its time.
pub fn level(
    words: &[String],
    copies: u32,
    place: &Place<'_>,
    folder: &Path,
    limit: Duration,
    stop: &Stop,
) -> Result<Level> {
    let measure = Mutex::new(Measure::new("bench.load").label("copies", copies.to_string()));
    let mut sampler = Sampler::new(folder);
    let (starts, good, bad) = (AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0));
    // Only those of the first round are kept: the others would say the same.
    let logs = (open_log(&folder.join("stdout.txt"))?, open_log(&folder.join("stderr.txt"))?);
    let (began, goes_on) = (Instant::now(), LEVEL.min(limit));
    // Why the last one that never started did not, and when the last one ended.
    let last: Mutex<(Option<String>, Duration)> = Mutex::default();
    std::thread::scope(|scope| {
        let one = || {
            for round in 0.. {
                let over = round > 0 && began.elapsed() >= goes_on;
                if over || stop.asked() || starts.fetch_add(1, Ordering::SeqCst) >= MOST_STARTS {
                    return;
                }
                let mut command = place.command(words);
                command.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
                if round == 0
                    && let (Ok(out), Ok(err)) = (logs.0.try_clone(), logs.1.try_clone())
                {
                    command.stdout(out).stderr(err);
                }
                let finished = measure_until(command, limit, stop);
                let ended = outcome(&finished, 0, stop);
                let mut measure = measure.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                match (&ended, finished) {
                    (Outcome::Accepted, Ok(finished)) => {
                        good.fetch_add(1, Ordering::SeqCst);
                        finished.record(&mut measure);
                    }
                    (Outcome::Stopped { .. }, _) => return,
                    (other, _) => {
                        bad.fetch_add(1, Ordering::SeqCst);
                        measure.failed(match other {
                            Outcome::Failed { why } => why.clone(),
                            Outcome::Rejected { failed } => failed.join(", "),
                            other => other.word().to_owned(),
                        });
                    }
                }
                drop(measure);
                let mut last = last.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                last.1 = began.elapsed();
                if let Outcome::Failed { why } = ended {
                    last.0 = Some(why);
                    // It would fail again at once, and thousands of times.
                    return;
                }
            }
        };
        for _ in 0..copies {
            if std::thread::Builder::new().spawn_scoped(scope, one).is_err() {
                bad.fetch_add(1, Ordering::SeqCst);
                let mut measure = measure.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                measure.failed("the system does not give more threads");
            }
        }
    });
    let machine = sampler.sample();
    let mut measure = measure.into_inner().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (last, until) = last.into_inner().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (good, bad) = (good.into_inner(), bad.into_inner());
    let per_s = f64::from(good) / until.as_secs_f64().max(1e-9);
    if good > 0 {
        measure.sample("runs_per_s", Unit::PerSecond, per_s);
    }
    if let Some(cpu) = machine.cpu {
        measure.sample("cpu_ratio", Unit::Ratio, cpu);
    }
    for (name, bytes) in
        [("memory_used_bytes", machine.memory_used_bytes), ("swap_used_bytes", machine.swap_used_bytes)]
    {
        if let Some(bytes) = bytes {
            measure.sample(name, Unit::Bytes, bytes as f64);
        }
    }
    measure.sample("failed_ratio", Unit::Ratio, f64::from(bad) / f64::from((good + bad).max(1)));
    let outcome = if stop.asked() {
        Outcome::Stopped { why: "somebody said stop".to_owned() }
    } else if good > bad {
        Outcome::Accepted
    } else if let Some(why) = last.filter(|_| good == 0) {
        Outcome::Failed { why }
    } else {
        Outcome::Rejected { failed: vec![format!("{bad} of {} programs failed", good + bad)] }
    };
    Ok(Level { outcome, measure, per_s, machine })
}

/// With less room than this on the disk, what a run says is about the disk.
const LEAST_DISK: u64 = 1 << 30;

/// Why a machine should not get more, if it should not: it is short of memory, too hot, or has no room on its disk.
pub fn full(machine: &HostSample) -> Option<&'static str> {
    if machine.memory_pressure == Some(Pressure::Critical) {
        Some("the machine is out of memory")
    } else if machine.thermal == Some(Thermal::Critical) {
        Some("the machine is too hot")
    } else {
        machine.disk_free_bytes.is_some_and(|free| free < LEAST_DISK).then_some("the disk is full")
    }
}

/// Looks at one level after another, and says when there should be no more.
#[derive(Debug, Default)]
pub struct Climb {
    best: Option<(u32, f64)>,
    for_nothing: usize,
    failed: u32,
}

impl Climb {
    /// Why there should be no higher level after this one, if there should not.
    pub fn after(&mut self, copies: u32, level: &Level, most_failures: u32) -> Option<String> {
        if let Some(why) = full(&level.machine) {
            return Some(format!("with {copies} at once {why}"));
        }
        if !level.outcome.accepted() {
            self.failed += 1;
            let enough = self.failed >= most_failures.max(1);
            return enough.then(|| format!("{} levels in a row failed, up to {copies} at once", self.failed));
        }
        self.failed = 0;
        match self.best {
            Some((best, per_s)) if level.per_s < per_s * WORTH => {
                self.for_nothing += 1;
                if level.per_s > per_s {
                    self.best = Some((best, level.per_s));
                }
                (self.for_nothing >= LEVELS_FOR_NOTHING).then(|| {
                    format!("saturated: from {best} at once on, more of them do not get more done ({copies} at once)")
                })
            }
            _ => {
                self.for_nothing = 0;
                self.best = Some((copies, level.per_s));
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn did(per_s: f64) -> Level {
        Level { outcome: Outcome::Accepted, measure: Measure::new("t"), per_s, machine: HostSample::default() }
    }

    fn climb(levels: &[(u32, Level)]) -> Option<(u32, String)> {
        let mut climb = Climb::default();
        levels.iter().find_map(|(copies, level)| Some((*copies, climb.after(*copies, level, 2)?)))
    }

    #[test]
    fn it_ends_when_more_programs_do_not_get_more_done() {
        assert_eq!(climb(&[(1, did(10.0)), (2, did(19.0)), (4, did(35.0)), (8, did(60.0))]), None);
        let (at, why) =
            climb(&[(1, did(10.0)), (2, did(20.0)), (4, did(20.5)), (8, did(19.0)), (16, did(90.0))]).unwrap();
        assert_eq!(at, 8);
        assert!(why.contains("from 2 at once on"), "{why}");
        // One bad level is not the end.
        assert_eq!(climb(&[(1, did(10.0)), (2, did(9.0)), (4, did(30.0)), (8, did(31.0))]), None);
    }

    #[test]
    fn it_ends_when_programs_fail_or_the_machine_is_full() {
        let failed = || Level { outcome: Outcome::TimedOut, ..did(0.0) };
        assert_eq!(climb(&[(1, did(1.0)), (2, failed()), (4, did(4.0)), (8, failed())]), None);
        assert_eq!(climb(&[(1, did(1.0)), (2, failed()), (4, failed())]).unwrap().0, 4);
        let machine = HostSample { memory_pressure: Some(Pressure::Critical), ..HostSample::default() };
        let (at, why) = climb(&[(1, Level { machine, ..did(1.0) })]).unwrap();
        assert_eq!(at, 1);
        assert!(why.contains("out of memory"), "{why}");
    }

    #[test]
    fn all_the_copies_run_at_once() {
        let folder = tempfile::tempdir().unwrap();
        // Each one waits until the four are there, so it only ends if they are there together.
        let script = "touch here-$$; while [ $(ls | grep -c here-) -lt 4 ]; do sleep 0.01; done; echo done";
        let words = ["sh", "-c", script].map(str::to_owned);
        let place = Place { folder: folder.path(), env: &BTreeMap::new(), cold: None, simulated: None };
        let limit = Duration::from_secs(20);
        let level = level(&words, 4, &place, folder.path(), limit, &Stop::default()).unwrap();
        assert_eq!(level.outcome, Outcome::Accepted, "{:?}", level.measure);
        assert!(level.measure.metrics["wall_ms"].samples.len() >= 4);
        assert!(level.per_s > 0.0 && level.measure.failures.is_empty());
        let said = std::fs::read_to_string(folder.path().join("stdout.txt")).unwrap();
        assert_eq!(said, "done\n".repeat(4));
    }

    #[test]
    fn programs_that_are_not_there_fail_once_each() {
        let folder = tempfile::tempdir().unwrap();
        let place = Place { folder: folder.path(), env: &BTreeMap::new(), cold: None, simulated: None };
        let words = ["no-such-program".to_owned()];
        let level = level(&words, 3, &place, folder.path(), Duration::from_secs(5), &Stop::default()).unwrap();
        assert!(matches!(level.outcome, Outcome::Failed { .. }));
        assert_eq!(level.measure.failures.values().sum::<u64>(), 3);
    }
}
