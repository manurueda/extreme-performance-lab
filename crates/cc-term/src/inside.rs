//! What a probe does from inside of the terminal that it measures.
//!
//! The probe starts the terminal with this program as its command and a file that says what to do. When it is done, the
//! answer is in another file. Both are on this computer and in a folder of the probe.

use crate::Size;
use crate::processes::{self, Usage};
use crate::recording::Recording;
use crate::replay::{Pace, Ready};
use crate::rng::Rng;
use crate::signals;
use crate::tty::Outer;
use lab_core::clock::{Clock, SystemClock};
use lab_core::measure::Measure;
use rustix::process::Pid;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// What to do.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    /// What to replay.
    pub recording: PathBuf,
    /// How many times, as fast as it can.
    pub rounds: u32,
    /// Instead of that, once and at its own pace.
    pub own_pace: bool,
    /// How many round trips of each kind to measure after that.
    pub round_trips: u32,
    /// The size that the terminal should have. We wait a little for it, because some begin with another one.
    pub size: Size,
    /// How long to leave the terminal alone before the beginning, so that its start is not in the numbers.
    pub settle_ms: u64,
    /// Begin when somebody types something.
    pub wait_for_go: bool,
    /// The programs of the terminal, to see what they use.
    pub whose: Option<Whose>,
    /// Where the answer goes.
    pub report: PathBuf,
}

/// The programs of a terminal: those that were started from here.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Whose {
    /// A program, or a folder with programs in it.
    pub path: PathBuf,
    /// Those that were there before, that are of somebody else.
    pub others: Vec<i32>,
}

impl Whose {
    /// The programs from here that run now are of others.
    pub fn from_now_on(path: &Path) -> Self {
        // The system says where a program is without links in the way.
        let path = path.canonicalize().unwrap_or_else(|_| path.to_owned());
        let mut whose = Self { path, others: Vec::new() };
        whose.others = whose.pids().into_iter().map(|pid| pid.as_raw_nonzero().get()).collect();
        whose
    }

    /// Those that run now and were not there before.
    pub fn pids(&self) -> Vec<Pid> {
        processes::all()
            .into_iter()
            .map(|one| one.pid)
            .filter(|pid| !self.others.contains(&pid.as_raw_nonzero().get()))
            .filter(|pid| processes::path(*pid).is_some_and(|path| path.starts_with(&self.path)))
            .collect()
    }

    /// What they have used until now, all together.
    pub fn usage(&self) -> Option<Usage> {
        processes::total(self.pids())
    }

    /// Asks them to end, and after a while makes them.
    pub fn end(&self, patience: Duration) {
        use rustix::process::{Signal, kill_process};
        let start = Instant::now();
        let mut asked = false;
        loop {
            let left = self.pids();
            let waited = start.elapsed();
            if left.is_empty() || waited > patience * 2 + Duration::from_secs(2) {
                return;
            }
            if waited > patience {
                let how = if waited > patience * 2 { Signal::KILL } else { Signal::TERM };
                if how == Signal::KILL || !asked {
                    asked = true;
                    for pid in left {
                        // It may have ended meanwhile.
                        let _ = kill_process(pid, how);
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// What came out.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Report {
    /// When this program began, by the monotonic clock of the machine.
    pub started_ns: u64,
    /// The size that the terminal had in the end.
    pub size: Option<String>,
    /// How many bytes each round wrote.
    pub bytes: u64,
    /// How long each round took.
    pub rounds_ms: Vec<f64>,
    /// How late each moment was, at its own pace.
    pub late_ms: Vec<f64>,
    /// How long the terminal took to answer while it played at its own pace.
    pub round_trips_ms: Vec<f64>,
    /// The other round trips.
    pub latency: Vec<Measure>,
    /// Time of the processor that the terminal used in all the rounds.
    pub cpu_ms: Option<f64>,
    /// The memory of the terminal before the first round.
    pub memory_before: Option<u64>,
    /// And after the last one.
    pub memory_after: Option<u64>,
    /// What went wrong.
    pub error: Option<String>,
}

/// A time in milliseconds.
pub fn millis(time: Duration) -> f64 {
    time.as_secs_f64() * 1e3
}

/// Does what the file says and leaves the answer where it says.
pub fn run(job: &Path) -> io::Result<()> {
    let job: Job = serde_json::from_slice(&std::fs::read(job)?)?;
    let mut report = Report { started_ns: SystemClock.now().mono_ns, ..Report::default() };
    if let Err(problem) = work(&job, &mut report) {
        report.error = Some(problem.to_string());
    }
    let bytes = serde_json::to_vec(&report)?;
    lab_core::jsonl::replace(&job.report, &bytes).map_err(io::Error::other)
}

fn work(job: &Job, report: &mut Report) -> io::Result<()> {
    signals::watch()?;
    let mut outer = Outer::open().ok_or_else(|| io::Error::other("there is no terminal here"))?;
    outer.raw()?;
    let ready = Ready::new(&Recording::read(&job.recording).map_err(io::Error::other)?);
    let start = Instant::now();
    while outer.size() != Some(job.size) && start.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(10));
    }
    report.size = outer.size().map(|size| size.to_string());
    signals::pause(Duration::from_millis(job.settle_ms));
    if job.wait_for_go {
        outer.write_all(b"\r")?;
        if outer.read_until(&mut [0; 64], Instant::now() + Duration::from_secs(120))?.is_none() {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "nobody said when to begin"));
        }
    }

    let usage = || job.whose.as_ref().and_then(Whose::usage);
    let before = usage();
    report.memory_before = before.map(|usage| usage.memory_bytes);
    report.bytes = ready.bytes() as u64;
    if job.own_pace {
        let played = ready.play(&outer, Pace::Own(1.0))?;
        report.late_ms = played.late.into_iter().map(millis).collect();
        report.round_trips_ms = played.round_trips.into_iter().map(millis).collect();
    } else {
        for _ in 0..job.rounds {
            report.rounds_ms.push(millis(ready.play(&outer, Pace::Fast)?.took));
        }
    }
    let after = usage();
    report.memory_after = after.map(|usage| usage.memory_bytes);
    report.cpu_ms = before.zip(after).map(|(before, after)| millis(after.cpu.saturating_sub(before.cpu)));
    if job.round_trips > 0 {
        let mut rng = Rng::new(Rng::fresh_seed());
        report.latency = crate::probe::latency::measure(&outer, job.round_trips, &mut rng)?;
    }
    Ok(())
}

/// Waits for the answer of [`run`], and reads it. Nothing: it did not come, or somebody asked us to end.
pub fn wait_report(path: &Path, limit: Duration) -> io::Result<Option<Report>> {
    let end = Instant::now() + limit;
    loop {
        match std::fs::read(path) {
            Ok(bytes) => return Ok(Some(serde_json::from_slice(&bytes)?)),
            Err(problem) if problem.kind() == io::ErrorKind::NotFound => {}
            Err(problem) => return Err(problem),
        }
        if Instant::now() >= end || !signals::pause(Duration::from_millis(5)) {
            return Ok(None);
        }
    }
}
