//! What a probe does from inside of the terminal that it measures.
//!
//! The probe starts the terminal with this program as its command and a file that says what to do. When it is done, the
//! answer is in another file. Both are on this computer and in a folder of the probe.

use crate::Size;
use crate::gate::{self, Gate};
use crate::probe::keys;
use crate::processes::{self, Usage};
use crate::pty::Session;
use crate::recording::Recording;
use crate::relay;
use crate::render::{Options, Renderer};
use crate::replay::{Pace, Ready};
use crate::rng::Rng;
use crate::signals;
use crate::tty::{Outer, Question};
use crate::window;
use lab_core::measure::Measure;
use rustix::process::Pid;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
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
    /// Ask what only the terminal itself answers to know that it has read everything, and nobody in between.
    pub far: bool,
    /// The programs of the terminal, to see what they use.
    pub whose: Option<Whose>,
    /// Between this and the terminal there is our light renderer, that draws so many times a second at most.
    pub renderer: Option<u32>,
    /// The number of that renderer, for who is behind it.
    pub behind: Option<i32>,
    /// It is one window of several that do the same at once.
    pub together: Option<Together>,
    /// Somebody looks at the window from outside, before the beginning and when all is done: the folder of their [`Gate`].
    pub looked_at: Option<PathBuf>,
    /// Instead of all of that, wait for keys, and say when they come to whoever listens at this socket.
    pub keys: Option<PathBuf>,
    /// Instead of all of that, show what comes through a socket that is made here: see [`window`].
    pub window: Option<PathBuf>,
    /// Where the answer goes.
    pub report: PathBuf,
}

impl Job {
    /// Nothing to do yet with this recording in a terminal of this size. The answer goes to `report`.
    pub fn new(recording: PathBuf, size: Size, report: PathBuf) -> Self {
        Self {
            recording,
            rounds: 0,
            own_pace: false,
            round_trips: 0,
            size,
            settle_ms: 0,
            wait_for_go: false,
            far: false,
            whose: None,
            renderer: None,
            behind: None,
            together: None,
            looked_at: None,
            keys: None,
            window: None,
            report,
        }
    }
}

/// How a window does its part with others.
///
/// All of them write the recording at once, as many times as the job says. Then one asks the terminal so many questions
/// while the others go on writing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Together {
    /// The folder of their [`Gate`].
    pub gate: PathBuf,
    /// Which one this is, from zero. The first one asks.
    pub number: usize,
    /// How many questions.
    pub questions: u32,
    /// How long it waits for the others each time.
    pub patience_ms: u64,
}

/// The steps of [`Together`]. A window that is looked at has the first, the second and the last one.
pub mod step {
    /// Our program runs in the window.
    pub const READY: &str = "ready";
    /// It has written everything. When it opens, all write.
    pub const WRITE: &str = "write";
    /// When it opens, one asks and the others write.
    pub const ASK: &str = "ask";
    /// The one that asks has its answers. When it opens, nobody writes any more.
    pub const REST: &str = "rest";
}

/// Puts jobs in a folder. Each program that is started with that folder takes one of them, so all windows of a terminal
/// can have the same command.
pub fn put_jobs(folder: &Path, jobs: &[Job]) -> io::Result<()> {
    for (number, job) in jobs.iter().enumerate() {
        gate::tell(&folder.join(format!("{number}.job")), &serde_json::to_string(job)?)?;
    }
    Ok(())
}

/// Takes a job of a folder, that nobody else takes, and leaves our number next to it.
fn take_job(folder: &Path) -> io::Result<PathBuf> {
    let mut jobs: Vec<PathBuf> = std::fs::read_dir(folder)?.filter_map(|entry| Some(entry.ok()?.path())).collect();
    jobs.retain(|path| path.extension().is_some_and(|extension| extension == "job"));
    jobs.sort();
    for job in jobs {
        let taken = job.with_extension("taken");
        match std::fs::rename(&job, &taken) {
            Ok(()) => {
                leave_numbers(&taken, &[rustix::process::getpid()])?;
                return Ok(taken);
            }
            // Somebody else was faster.
            Err(problem) if problem.kind() == io::ErrorKind::NotFound => {}
            Err(problem) => return Err(problem),
        }
    }
    Err(io::Error::new(io::ErrorKind::NotFound, "there is nothing left to do here"))
}

fn leave_numbers(job: &Path, pids: &[Pid]) -> io::Result<()> {
    let lines: Vec<String> = pids.iter().map(|pid| pid.as_raw_nonzero().to_string()).collect();
    gate::tell(&job.with_extension("pids"), &lines.join("\n"))
}

/// Ends whoever took a job of this folder and is still there, after this long. Most have ended with their window.
pub fn end_all(folder: &Path, patience: Duration) {
    let Ok(us) = std::env::current_exe().and_then(|us| us.canonicalize()) else { return };
    let start = Instant::now();
    loop {
        let entries = std::fs::read_dir(folder).into_iter().flatten().filter_map(|entry| Some(entry.ok()?.path()));
        let left: Vec<Pid> = entries
            .filter(|path| path.extension().is_some_and(|extension| extension == "pids"))
            .filter_map(|path| std::fs::read_to_string(path).ok())
            .flat_map(|text| text.lines().filter_map(|line| Pid::from_raw(line.parse().ok()?)).collect::<Vec<_>>())
            // Their number can be of somebody else by now, who is not our program.
            .filter(|pid| processes::path(*pid).is_some_and(|path| path == us))
            .collect();
        if left.is_empty() || start.elapsed() > patience + Duration::from_secs(2) {
            return;
        }
        if start.elapsed() > patience {
            for pid in left {
                // It may have ended meanwhile.
                let _ = rustix::process::kill_process(pid, rustix::process::Signal::KILL);
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The programs of a terminal: those of ours that run from here.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Whose {
    /// A program, or a folder with programs in it.
    pub path: PathBuf,
    /// The owner of the computer can use it too, at any moment. Ours are those that were started with this folder among
    /// their words, and what they start. Nothing: it is a copy that nobody else has.
    pub folder: Option<PathBuf>,
}

impl Whose {
    /// Those that are told something of this folder, which only we use.
    pub fn with(path: &Path, folder: &Path) -> Self {
        // The system says where a program is without links in the way.
        let path = path.canonicalize().unwrap_or_else(|_| path.to_owned());
        Self { path, folder: Some(folder.to_owned()) }
    }

    /// Those that run now.
    pub fn pids(&self) -> Vec<Pid> {
        let mut all: Vec<Pid> = processes::all().into_iter().map(|one| one.pid).collect();
        all.retain(|pid| self.runs_from_here(*pid));
        if let Some(folder) = &self.folder {
            let told = |pid: &&Pid| processes::was_told(**pid, folder.as_os_str().as_bytes());
            let ours = processes::with_children(&all.iter().filter(told).copied().collect::<Vec<_>>());
            all.retain(|pid| ours.contains(&pid.as_raw_nonzero().get()));
        }
        all
    }

    fn runs_from_here(&self, pid: Pid) -> bool {
        processes::path(pid).is_some_and(|path| path.starts_with(&self.path))
    }

    /// What they have used until now, all together.
    pub fn usage(&self) -> Option<Usage> {
        processes::total(self.pids())
    }

    /// What each one has used until now, by its number.
    pub fn each(&self) -> BTreeMap<i32, Usage> {
        processes::each(self.pids())
    }

    /// Asks them to end, and after a while makes them.
    pub fn end(&self, patience: Duration) {
        let mut known = HashSet::new();
        let who = || {
            // One that has lost who started it is still ours.
            known.extend(self.pids());
            known.retain(|pid| self.runs_from_here(*pid));
            known.iter().copied().collect()
        };
        processes::end(who, patience);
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
    /// When the first round began, by the same clock.
    pub began_ns: u64,
    /// When the last one was over.
    pub ended_ns: u64,
    /// How late each moment was, at its own pace.
    pub late_ms: Vec<f64>,
    /// How long the terminal took to answer while it played at its own pace, or while other windows wrote.
    pub round_trips_ms: Vec<f64>,
    /// How many of those questions had no answer.
    pub silent: u64,
    /// The other round trips.
    pub latency: Vec<Measure>,
    /// Time of the processor that the terminal used in all the rounds.
    pub cpu_ms: Option<f64>,
    /// The memory of the terminal before the first round.
    pub memory_before: Option<u64>,
    /// And after the last one.
    pub memory_after: Option<u64>,
    /// Time of the processor that our renderer used in all the rounds, if it was in between.
    pub renderer_cpu_ms: Option<f64>,
    /// The memory of that renderer after the last one.
    pub renderer_memory: Option<u64>,
    /// What went wrong.
    pub error: Option<String>,
}

/// A time in milliseconds.
pub fn millis(time: Duration) -> f64 {
    time.as_secs_f64() * 1e3
}

/// Does what the file says and leaves the answer where it says. If it is a folder, one of the jobs of [`put_jobs`].
pub fn run(path: &Path) -> io::Result<()> {
    let path = if path.is_dir() { take_job(path)? } else { path.to_owned() };
    let job: Job = serde_json::from_slice(&std::fs::read(&path)?)?;
    let mut report = Report { started_ns: gate::now_ns(), ..Report::default() };
    let done = match job.renderer {
        Some(frames_per_second) => match put_renderer_between(&path, &job, frames_per_second) {
            // Whoever is behind it has answered.
            Ok(()) if job.report.exists() => return Ok(()),
            Ok(()) => Err(io::Error::other("what was behind the renderer did not answer")),
            Err(problem) => Err(problem),
        },
        None => work(&job, &mut report),
    };
    if let Err(problem) = done {
        report.error = Some(problem.to_string());
    }
    let bytes = serde_json::to_vec(&report)?;
    lab_core::jsonl::replace(&job.report, &bytes).map_err(io::Error::other)
}

/// Does the job in a terminal of ours, and gives what comes out to the real one through our renderer: what
/// `cc-term render` does with any program.
fn put_renderer_between(path: &Path, job: &Job, frames_per_second: u32) -> io::Result<()> {
    signals::watch()?;
    let mut outer = Outer::open().ok_or_else(|| io::Error::other("there is no terminal here"))?;
    outer.raw()?;
    wait_size(&outer, job.size);
    let size = outer.size().unwrap_or(job.size);
    let us = rustix::process::getpid();
    let behind = Job { renderer: None, behind: Some(us.as_raw_nonzero().get()), ..job.clone() };
    let inner = path.with_extension("behind");
    gate::tell(&inner, &serde_json::to_string(&behind)?)?;
    let options = Options { frames_per_second, ..Options::default() };
    let mut renderer = Renderer::new(size, relay::where_to_start(&outer), options);
    let mut command = Command::new(std::env::current_exe()?);
    let mut session = Session::start(command.arg("inside").arg(&inner), size)?;
    leave_numbers(path, &[us, session.pid()])?;
    relay::run(&mut session, Some(&outer), &mut renderer, &mut |bytes| outer.write_all(bytes)).map(|_| ())
}

/// Waits a little for the size that the terminal should have, because some begin with another one.
fn wait_size(outer: &Outer, size: Size) {
    let start = Instant::now();
    while outer.size() != Some(size) && start.elapsed() < Duration::from_secs(2) {
        if !signals::pause(Duration::from_millis(10)) {
            return;
        }
    }
}

/// How long it waits for whoever looks at the window, who is not so patient.
const LOOKED_AT: Duration = Duration::from_secs(300);

fn work(job: &Job, report: &mut Report) -> io::Result<()> {
    signals::watch()?;
    let mut outer = Outer::open().ok_or_else(|| io::Error::other("there is no terminal here"))?;
    outer.raw()?;
    if let Some(socket) = &job.window {
        wait_size(&outer, job.size);
        return window::show(&outer, socket);
    }
    let ready = Ready::new(&Recording::read(&job.recording).map_err(io::Error::other)?);
    let ready = ready.asking(if job.far { Question::Attributes } else { Question::Status });
    wait_size(&outer, job.size);
    report.size = outer.size().map(|size| size.to_string());
    report.bytes = ready.bytes() as u64;
    if let Some(together) = &job.together {
        return work_together(job, together, &outer, &ready, report);
    }
    let looked_at = job.looked_at.as_ref().map(Gate::new);
    if let Some(gate) = &looked_at {
        gate.arrive(step::READY, 0)?;
        gate.wait(step::WRITE, LOOKED_AT)?;
    }
    signals::pause(Duration::from_millis(job.settle_ms));
    if let Some(socket) = &job.keys {
        return keys::listen(&outer, &ready, socket);
    }
    if job.wait_for_go {
        outer.write_all(b"\r")?;
        if outer.read_until(&mut [0; 64], Instant::now() + Duration::from_secs(120))?.is_none() {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "nobody said when to begin"));
        }
    }

    let usage = || job.whose.as_ref().and_then(Whose::usage);
    let before = usage();
    report.memory_before = before.map(|usage| usage.memory_bytes);
    if job.own_pace {
        let played = ready.play(&outer, Pace::Own(1.0))?;
        report.late_ms = played.late.into_iter().map(millis).collect();
        report.round_trips_ms = played.round_trips.into_iter().map(millis).collect();
    } else {
        write_all_rounds(job, &outer, &ready, report)?;
    }
    let after = usage();
    report.memory_after = after.map(|usage| usage.memory_bytes);
    report.cpu_ms = before.zip(after).map(|(before, after)| millis(after.cpu.saturating_sub(before.cpu)));
    if job.round_trips > 0 {
        let mut rng = Rng::new(Rng::fresh_seed());
        report.latency = crate::probe::latency::measure(&outer, job.round_trips, &mut rng)?;
    }
    if let Some(gate) = &looked_at {
        // The window goes when we do, and then nobody could say how it was.
        gate.arrive(step::REST, 0)?;
        gate.wait(step::REST, LOOKED_AT)?;
    }
    Ok(())
}

/// The recording as fast as the terminal takes it, so many times.
fn write_all_rounds(job: &Job, outer: &Outer, ready: &Ready, report: &mut Report) -> io::Result<()> {
    let renderer = || job.behind.and_then(Pid::from_raw).and_then(processes::usage);
    let before = renderer();
    report.began_ns = gate::now_ns();
    for _ in 0..job.rounds {
        report.rounds_ms.push(millis(ready.play(outer, Pace::Fast)?.took));
    }
    report.ended_ns = gate::now_ns();
    let after = renderer();
    report.renderer_memory = after.map(|usage| usage.memory_bytes);
    report.renderer_cpu_ms = before.zip(after).map(|(before, after)| millis(after.cpu.saturating_sub(before.cpu)));
    Ok(())
}

/// How long an answer can take while others write. After that there is none.
const ANSWER: Duration = Duration::from_secs(2);

/// After so many questions without an answer in a row, there will be none.
const ENOUGH: u64 = 3;

fn work_together(job: &Job, together: &Together, outer: &Outer, ready: &Ready, report: &mut Report) -> io::Result<()> {
    let gate = Gate::new(&together.gate);
    let patience = Duration::from_millis(together.patience_ms);
    gate.arrive(step::READY, together.number)?;
    gate.wait(step::WRITE, patience)?;
    write_all_rounds(job, outer, ready, report)?;
    gate.arrive(step::WRITE, together.number)?;
    gate.wait(step::ASK, patience)?;
    if together.number > 0 {
        let (end, mut looked) = (Instant::now() + patience, Instant::now());
        return ready.keep_writing(outer, &mut || {
            // To look costs little, but not nothing, and a fast terminal takes a piece in less than that.
            if looked.elapsed() < Duration::from_millis(20) {
                return false;
            }
            looked = Instant::now();
            signals::stopped().is_some() || looked > end || gate.is_open(step::REST)
        });
    }
    let mut rng = Rng::new(Rng::fresh_seed());
    let mut in_a_row = 0;
    for _ in 0..together.questions {
        // Not always at the same distance from the moment in which it draws.
        if in_a_row == ENOUGH || !signals::pause(Duration::from_micros(rng.between(500, 12_000) as u64)) {
            break;
        }
        let start = Instant::now();
        if outer.ask(Question::Attributes, ANSWER)?.is_some() {
            report.round_trips_ms.push(millis(start.elapsed()));
            in_a_row = 0;
        } else {
            report.silent += 1;
            in_a_row += 1;
            // If it comes later, it is not the answer to the next one.
            outer.forget_input();
        }
    }
    gate.arrive(step::REST, together.number)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_job_of_a_folder_is_for_one_and_no_more() {
        let folder = tempfile::tempdir().unwrap();
        let job = |number| Job::new("x".into(), Size::USUAL, format!("{number}").into());
        put_jobs(folder.path(), &(0..20).map(job).collect::<Vec<_>>()).unwrap();
        let mut taken: Vec<PathBuf> = std::thread::scope(|scope| {
            let all: Vec<_> = (0..20).map(|_| scope.spawn(|| take_job(folder.path()).unwrap())).collect();
            all.into_iter().map(|one| one.join().unwrap()).collect()
        });
        taken.sort();
        taken.dedup();
        assert_eq!(taken.len(), 20);
        assert_eq!(take_job(folder.path()).unwrap_err().kind(), io::ErrorKind::NotFound);
        let first: Job = serde_json::from_slice(&std::fs::read(&taken[0]).unwrap()).unwrap();
        assert_eq!(first.report, PathBuf::from("0"));
    }

    #[test]
    fn what_somebody_else_started_is_not_ours_and_goes_on() {
        let folder = tempfile::tempdir().unwrap();
        let bash = |script: &str, name: &Path| {
            let mut command = Command::new("/bin/bash");
            command.arg("-c").arg(script).arg(name).spawn().unwrap()
        };
        let forever = "while :; do sleep 0.2; done";
        let mut other = bash(forever, Path::new("somebody"));
        let mut ours = bash(&format!("/bin/bash -c '{forever}' & wait"), folder.path());
        let whose = Whose::with(Path::new("/bin/bash"), folder.path());
        let start = Instant::now();
        // The one that ours starts is not told anything of the folder. Now and then there is one more, that is about to be
        // `sleep`.
        let there = loop {
            let there = whose.pids();
            if there.len() == 2 {
                break there;
            }
            assert!(start.elapsed() < Duration::from_secs(60), "{there:?}");
            std::thread::sleep(Duration::from_millis(10));
        };
        assert!(there.contains(&Pid::from_child(&ours)), "{there:?}");
        assert!(!there.contains(&Pid::from_child(&other)));
        whose.end(Duration::from_millis(50));
        ours.wait().unwrap();
        assert!(there.iter().all(|pid| processes::path(*pid).is_none()), "{there:?}");
        assert_eq!(other.try_wait().unwrap(), None);
        other.kill().unwrap();
        other.wait().unwrap();
    }
}
