//! The tests or the programs of one Cargo workspace, shared among several machines.
//!
//! [`tests()`] builds the tests once, here, and runs them in parts. [`build()`] makes whole programs, each one on one
//! machine. Whoever is free takes the next part. If a machine dies, another one gets its part, and each part has one
//! result that counts.
//!
//! [`crates()`] is another way: Cargo builds here as always, and the others make the code of some of its libraries.

mod build;
mod cargo;
mod crates;
mod machines;
mod share;
mod tests;
mod work;

pub use build::{Artifact, BuildOptions, build};
pub use cargo::Select;
pub use crates::{CratesOptions, crates, instead};
pub use tests::{Runner, TestOptions, tests};

use crate::compare::{Verdict, verdict};
use crate::hosts::Host;
use crate::run::{Times, ms};
use crate::ssh::Ssh;
use anyhow::{Result, bail};
use lab_core::Observed;
use lab_core::measure::{Measure, Unit};
use machines::Machine;
use serde::Serialize;
use share::{Attempt, share};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Who does the work.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Who {
    /// All the machines.
    #[default]
    Spread,
    /// Only this one, as somebody without other machines would.
    Here,
    /// First one way and then the other, to compare them.
    Both,
}

/// What both ways to share have in common.
#[derive(Debug, Clone)]
pub struct Options {
    /// The program that takes us there.
    pub ssh: Ssh,
    /// The other machines.
    pub hosts: Vec<(String, Host)>,
    /// Whether this one takes parts too.
    pub here: bool,
    /// A folder of the workspace.
    pub folder: PathBuf,
    /// What to build.
    pub select: Select,
    /// Files that do not leave this machine, besides those that Git ignores.
    pub leave_out: Vec<String>,
    /// Variables of here that the other machines get.
    pub env: Vec<String>,
    /// How long each part has.
    pub time: Duration,
    /// Whether a machine takes part too when nobody knows whether programs of one run on the other.
    pub perhaps: bool,
    /// Who does it.
    pub who: Who,
    /// If both do it, whether this machine alone goes first.
    pub here_first: bool,
}

/// How one part ended.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Done {
    /// Whether all went well.
    pub fine: bool,
    /// How many tests passed. Nothing if the program does not say.
    pub passed: Option<u64>,
    /// How many did not.
    pub failed: Option<u64>,
    /// Which ones did not, as far as somebody says.
    pub failures: Vec<String>,
    /// The end of what it said, if it did not go well.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
    /// The program that it made.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artifact: Option<Artifact>,
    /// The tests that ended, to compare them with those that there are.
    #[serde(skip)]
    pub(crate) ran: Vec<String>,
}

/// One part, with the only result that counts.
#[derive(Debug, Clone, Serialize)]
pub struct Part {
    /// What it is.
    pub name: String,
    /// Which machine did it.
    pub machine: String,
    /// How it ended.
    #[serde(flatten)]
    pub done: Done,
}

/// What one machine did.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Share {
    /// How many parts have their result from it.
    pub parts: u64,
    /// How long it worked, by the clock of this machine.
    pub work_ms: f64,
    /// What it took besides that: connecting, sending, preparing and bringing back.
    pub way_ms: f64,
    /// Of that, only sending.
    pub send_ms: f64,
    /// How much was sent to it.
    pub sent_bytes: u64,
    /// How much came back.
    pub received_bytes: u64,
    /// Why it could not go on, if it could not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gone: Option<String>,
}

impl Share {
    fn add(&mut self, times: &Times) {
        self.work_ms += times.command_ms;
        self.way_ms += times.total_ms - times.command_ms;
        self.send_ms += times.send_ms;
        self.sent_bytes += times.sent_bytes;
        self.received_bytes += times.received_bytes;
    }
}

/// How all of it went.
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    /// `tests`, `build` or `crates`.
    pub what: &'static str,
    /// `nextest`, or `plain` for the test programs themselves. For programs, `cargo`.
    pub how: &'static str,
    /// Whether everything has a result and all of them are good.
    pub fine: bool,
    /// Every part that has a result.
    pub parts: Vec<Part>,
    /// What each machine did.
    pub machines: BTreeMap<String, Share>,
    /// Machines that could not take part, and why.
    pub refused: BTreeMap<String, String>,
    /// What is wrong and belongs to no part.
    pub problems: Vec<String>,
    /// What there is to know.
    pub notes: Vec<String>,
    /// Building the tests, once and here. It is in no other time.
    pub build_ms: f64,
    /// Looking at the machines and getting ready what is sent.
    pub prepare_ms: f64,
    /// From the first question to a machine until the last result, without `build_ms`. Nothing if nobody shared.
    pub wall_ms: Option<f64>,
    /// What the same would take on this machine alone.
    pub here_ms: Observed<f64>,
    /// What the numbers say. Nothing if one of the two times is not known.
    pub verdict: Option<Verdict>,
}

/// Something that can be shared.
trait Task: Sync {
    fn parts(&self) -> usize;
    fn name(&self, part: usize) -> String;
    /// Whether only this machine can do it.
    fn only_here(&self, part: usize) -> bool;
    /// Tries one part on one machine, and says what it took.
    fn attempt(&self, machine: &Machine, part: usize) -> Result<(Attempt<Done>, Times)>;
    /// Does all of it on this machine, as somebody without others would, and says what it took.
    fn alone(&self) -> Result<f64>;
    /// Whether what has no part is right, such as that every test has run once.
    fn check(&self, parts: &[Part]) -> Result<Vec<String>>;
    /// What this machine alone would take, from the times of what it did. Only if nobody measured it.
    fn guess(&self, share: &Share) -> Observed<f64>;
}

/// What is known before anything is shared.
struct Begin {
    what: &'static str,
    how: &'static str,
    refused: BTreeMap<String, String>,
    notes: Vec<String>,
    build_ms: f64,
    prepare_ms: f64,
}

/// Does it with the others, or on this machine alone, or both, and says how it went.
fn go(
    options: &Options,
    begin: Begin,
    alone: impl Fn() -> Result<f64>,
    shared: impl Fn(&mut Report) -> Result<()>,
) -> Result<Report> {
    let mut report = Report {
        what: begin.what,
        how: begin.how,
        fine: true,
        parts: Vec::new(),
        machines: BTreeMap::new(),
        refused: begin.refused,
        problems: Vec::new(),
        notes: begin.notes,
        build_ms: begin.build_ms,
        prepare_ms: begin.prepare_ms,
        wall_ms: None,
        here_ms: Observed::unknown("nobody measured it: --compare does"),
        verdict: None,
    };
    let alone = |report: &mut Report| match alone() {
        Ok(took) => report.here_ms = Observed::Known(took),
        Err(why) if options.who == Who::Here => {
            report.fine = false;
            report.problems.push(format!("on this machine alone: {why:#}"));
        }
        Err(why) => report.here_ms = Observed::unknown(format!("on this machine alone it did not end well: {why:#}")),
    };
    if options.who == Who::Here || (options.who == Who::Both && options.here_first) {
        alone(&mut report);
    }
    if options.who != Who::Here {
        shared(&mut report)?;
    }
    if options.who == Who::Both && !options.here_first {
        alone(&mut report);
    }
    Ok(report)
}

/// The same for something that has parts, of which each machine takes one after another.
fn in_parts(options: &Options, task: &dyn Task, machines: &[Machine], begin: Begin) -> Result<Report> {
    let mut report = go(options, begin, || task.alone(), |report| shared(task, machines, report))?;
    if options.who == Who::Spread
        && let Some(share) = report.machines.get("here")
    {
        report.here_ms = task.guess(share);
    }
    if let (Some(here), Some(wall)) = (report.here_ms.value(), report.wall_ms) {
        report.verdict = Some(cost(*here, wall, &report.machines));
    }
    Ok(report)
}

fn shared(task: &dyn Task, machines: &[Machine], report: &mut Report) -> Result<()> {
    let start = Instant::now();
    let shares = Mutex::new(vec![Share::default(); machines.len()]);
    let is_here: Vec<_> = machines.iter().map(|one| one.host.is_none()).collect();
    let only_here = (0..task.parts()).map(|part| task.only_here(part)).collect();
    let out = share(only_here, &is_here, |machine, part| {
        let begun = Instant::now();
        let (attempt, times) = task.attempt(&machines[machine], part).unwrap_or_else(|why| {
            // What it did is lost, and all of it was in vain.
            let times = Times { total_ms: ms(begun), ..Default::default() };
            (Attempt::Gone(format!("{why:#}")), times)
        });
        let mut shares = shares.lock().unwrap_or_else(PoisonError::into_inner);
        shares[machine].add(&times);
        attempt
    });
    let mut shares = shares.into_inner().unwrap_or_else(PoisonError::into_inner);
    // What a machine says can have its address. In a report it has the name that its owner gives it.
    let named = |machine: usize, why: String| {
        let one = &machines[machine];
        one.host.as_ref().map_or(why.clone(), |host| why.replace(&host.address, &one.name))
    };
    for (machine, why) in out.gone {
        shares[machine].gone = Some(named(machine, why));
    }
    for (part, machine, why) in out.moved {
        let why = named(machine, why);
        report.notes.push(format!("{} came here from {}: {why}", task.name(part), machines[machine].name));
    }
    for (part, done) in out.done.into_iter().enumerate() {
        let Some((machine, done)) = done else {
            report.problems.push(format!("nobody could do {}", task.name(part)));
            continue;
        };
        shares[machine].parts += 1;
        report.parts.push(Part { name: task.name(part), machine: machines[machine].name.clone(), done });
    }
    report.wall_ms = Some(report.prepare_ms + ms(start));
    report.machines = machines.iter().map(|one| one.name.clone()).zip(shares).collect();
    if report.problems.is_empty() {
        report.problems = task.check(&report.parts)?;
    }
    report.fine = report.problems.is_empty() && report.parts.iter().all(|part| part.done.fine);
    Ok(())
}

/// What the way cost against what was saved. The work is that of the machine that worked for longest, because the others
/// were waiting for it, and the way is all the rest.
fn cost(here_ms: f64, wall_ms: f64, machines: &BTreeMap<String, Share>) -> Verdict {
    let work = machines.values().map(|one| one.work_ms).fold(0.0, f64::max).min(wall_ms);
    let sender = machines.values().max_by(|one, other| one.send_ms.total_cmp(&other.send_ms));
    let (send_ms, sent_bytes) = sender.map_or((0.0, 0), |one| (one.send_ms, one.sent_bytes));
    // They can send at the same time as others work.
    let send_ms = send_ms.min(wall_ms - work);
    verdict(&[here_ms], &[Times { command_ms: work, send_ms, sent_bytes, total_ms: wall_ms, ..Default::default() }])
}

/// Measures it this many times. `once` says how one of them goes, and gets its number.
pub fn probe(
    what: &str,
    who: Who,
    hosts: &[(String, Host)],
    samples: u32,
    mut once: impl FnMut(u32) -> Result<Report>,
) -> Measure {
    let names: Vec<_> = hosts.iter().map(|(name, _)| name.as_str()).collect();
    let mut measure = Measure::new("remote.spread").label("what", what).label("hosts", names.join("+"));
    for sample in 0..samples {
        let report = match once(sample) {
            Ok(report) if report.fine => report,
            Ok(report) => {
                let bad = report.parts.iter().find(|part| !part.done.fine).map(|part| format!("{} failed", part.name));
                let why = report.problems.first().cloned().or(bad).unwrap_or_default();
                measure.failed(why.lines().next().unwrap_or_default());
                continue;
            }
            Err(why) => {
                let why = hosts.iter().fold(format!("{why:#}"), |why, (name, host)| why.replace(&host.address, name));
                measure.failed(why.lines().next().unwrap_or_default());
                continue;
            }
        };
        measure.labels.insert("how".to_owned(), report.how.to_owned());
        let here = report.here_ms.measured().copied();
        // Whoever compares two arms finds the same name in both.
        if let Some(wall) = if who == Who::Here { here } else { report.wall_ms } {
            measure.sample("wall_ms", Unit::Ms, wall);
        }
        if who == Who::Here {
            continue;
        }
        let shares = || report.machines.values();
        measure.sample("way_ms", Unit::Ms, shares().map(|one| one.way_ms).sum());
        measure.sample("sent_bytes", Unit::Bytes, shares().map(|one| one.sent_bytes as f64).sum());
        measure.sample("received_bytes", Unit::Bytes, shares().map(|one| one.received_bytes as f64).sum());
        measure.sample("machines_lost", Unit::Count, shares().filter(|one| one.gone.is_some()).count() as f64);
        if let (Some(here), Some(wall)) = (here, report.wall_ms) {
            measure.sample("here_ms", Unit::Ms, here);
            measure.sample("saved_ms", Unit::Ms, here - wall);
        }
        if let Some(from) = report.verdict.as_ref().and_then(|verdict| verdict.worth_from_ms.value()) {
            measure.sample("worth_from_ms", Unit::Ms, *from);
        }
        for (name, why) in &report.refused {
            let note = format!("{name} did not take part: {why}");
            if !measure.notes.contains(&note) {
                measure.notes.push(note);
            }
        }
    }
    measure
}

/// Looks at what somebody asks for before anything begins.
fn sane(options: &Options) -> Result<()> {
    if options.hosts.is_empty() && !options.here {
        bail!("there is no machine to do it");
    }
    if options.hosts.iter().any(|(name, _)| name == "here") {
        bail!("`here` is this machine: call the one in hosts.toml something else");
    }
    Ok(())
}

#[cfg(test)]
mod checks {
    use super::*;

    #[test]
    fn the_way_is_all_that_is_not_the_longest_work() {
        let one = |work_ms, send_ms, sent_bytes| Share { work_ms, send_ms, sent_bytes, ..Default::default() };
        let machines = BTreeMap::from([
            ("here".to_owned(), one(4000.0, 0.0, 0)),
            ("mini".to_owned(), one(3000.0, 500.0, 50_000_000)),
        ]);
        // 10 s alone, and 5 s with another one: 4 of work, half of one sending, and half of one for the rest.
        let said = cost(10_000.0, 5000.0, &machines);
        assert_eq!((said.saved_ms, said.fixed_ms), (5000.0, 500.0));
        // Sharing leaves 40 % of the work, so what costs half a second is paid from 833 ms on.
        assert_eq!(said.worth_from_ms.value().map(|ms| ms.round()), Some(833.0));
        assert_eq!(said.worth_up_to_bytes.value(), Some(&550_000_000.0));
        let worse = cost(3000.0, 5000.0, &machines);
        assert!(worse.saved_ms < 0.0 && worse.worth_from_ms.value().is_none());
    }
}
