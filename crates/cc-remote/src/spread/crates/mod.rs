//! The libraries of a build one by one: this machine compiles all of them until their metadata is done, and their code is
//! made by whoever is free first, here or on another machine.
//!
//! Cargo goes on as always. It calls [`instead()`] in the place of rustc, and what it finds in its folders is what its
//! own rustc writes: the metadata always is, and the code of another machine only gets a place if it has the same
//! metadata inside. That one has a hash of all that the library is, of its bodies too, so whoever has the same has
//! compiled the same.

mod desk;
mod hand;
mod here;
mod needs;
mod rustc;
mod there;
mod turns;

pub use hand::instead;

use super::cargo::{Workspace, hear};
use super::machines::{FIRST, Machine, Need, gather};
use super::{Begin, Done, Options, Part, Report, Share, Who, go, sane};
use crate::run::ms;
use anyhow::{Context, Result, bail};
use cc_cache::files::Patterns;
use desk::Desk;
use needs::{Needs, Wanted};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::process::{Resource, getrlimit, setrlimit};
use std::collections::BTreeMap;
use std::os::unix::fs::symlink;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tempfile::TempDir;
use there::Other;
use turns::Rules;

/// A library that takes less than this until its metadata is done is made here. In builds of this repository on GitHub,
/// four of ten libraries took longer, and they had more than nine tenths of the code.
const LEAST: Duration = Duration::from_millis(250);

/// How many files we want to have open at once. A Mac gives 256 if nobody asks for more.
const FILES: u64 = 4096;

/// How to share the libraries of a build.
#[derive(Debug, Clone, Default)]
pub struct CratesOptions {
    /// Whether the test programs are made too.
    pub tests: bool,
    /// How many compilers work here at once. One for each processor if nobody says.
    pub jobs: Option<u32>,
    /// Begin from nothing, and leave nothing for the next time. To compare, it is always so.
    pub cold: bool,
    /// Make everything here, and let the others make the code of all libraries again, to see whether it is the same.
    pub check: bool,
}

/// Builds a workspace with Cargo, in the folder where Cargo always does it, while other machines help with the libraries.
/// The program that calls this has to call [`instead()`] before anything else.
pub fn crates(options: &Options, how: &CratesOptions) -> Result<Report> {
    sane(options)?;
    let start = Instant::now();
    let mut options = options.clone();
    if options.who == Who::Here {
        options = Options { hosts: Vec::new(), here: true, ..options };
    }
    if how.check && options.who != Who::Spread {
        bail!("whoever compares the code does not compare the time");
    }
    let space = Workspace::find(&options.folder)?;
    space.chosen(&options.select)?;
    let stage = tempfile::tempdir()?;
    symlink("/", stage.path().join("r"))?;
    std::fs::create_dir(stage.path().join("d"))?;
    symlink(&space.workspace_root, stage.path().join("w"))?;
    let leaves = space.leaves(&options.leave_out)?;
    let first: Vec<_> = FIRST.iter().filter(|path| leaves.takes(path)).map(|path| (*path).to_owned()).collect();
    let tree = space.read(&Patterns::new(&first)?)?;
    let (machines, refused) = gather(&options, &space.workspace_root, stage.path(), &tree, Need::Crates)?;

    let mut notes = Vec::new();
    if std::env::var_os("RUSTC_WRAPPER").is_some_and(|wrapper| !wrapper.is_empty()) {
        notes.push("your RUSTC_WRAPPER does nothing here: this program has its place".to_owned());
    }
    let target = if how.cold || how.check || options.who != Who::Spread { Some(tempfile::tempdir()?) } else { None };
    let mut free = match &target {
        Some(target) => vec![std::fs::canonicalize(target.path())?],
        None => [Some(space.target_directory), space.build_directory].into_iter().flatten().collect(),
    };
    let home = std::env::var_os("CARGO_HOME").map(PathBuf::from);
    if let Some(home) = home.or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".cargo"))) {
        free.extend(["registry/src", "git/checkouts"].map(|folder| home.join(folder)));
    }
    let root = space.workspace_root;
    let needs = Needs::new(stage.path().to_owned(), root.clone(), leaves, free, options.env.clone());
    let build = Crates { options: &options, how, root, machines, needs, target };
    let begin = Begin { what: "crates", how: "cargo", refused, notes, build_ms: 0.0, prepare_ms: ms(start) };
    go(&options, begin, || build.alone(), |report| build.shared(report))
}

struct Crates<'a> {
    options: &'a Options,
    how: &'a CratesOptions,
    root: PathBuf,
    machines: Vec<Machine>,
    needs: Needs,
    /// Where Cargo builds, if it is not where it always does.
    target: Option<TempDir>,
}

/// What everybody who works in it has at hand.
struct Floor<'a> {
    desk: Desk,
    needs: &'a Needs,
    options: &'a Options,
    check: bool,
    /// A folder where only this user enters.
    place: &'a Path,
    tally: Mutex<Tally>,
}

/// Who did what.
#[derive(Debug, Default)]
struct Tally {
    /// For each library that could go: its name, who made its code, and whether that is what this machine makes.
    made: Vec<(String, String, bool)>,
    /// What only this machine makes, for each reason.
    stayed: BTreeMap<String, Vec<String>>,
    /// Libraries whose code another machine could not make, and why.
    back: Vec<String>,
}

impl Floor<'_> {
    fn tally(&self) -> MutexGuard<'_, Tally> {
        self.tally.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes down who made the code of a library. `fine` is false if it is not what this machine makes.
    fn did(&self, wanted: &Wanted, machine: &str, fine: bool) {
        self.tally().made.push((wanted.name(), machine.to_owned(), fine));
    }

    /// Writes down why something does not go anywhere.
    fn stays(&self, wanted: &Wanted, why: String) {
        self.tally().stayed.entry(why).or_default().push(wanted.name());
    }

    /// Gives a thread to everybody whom Cargo calls, until it ends.
    fn door<'scope>(&'scope self, scope: &'scope std::thread::Scope<'scope, '_>, listener: &UnixListener) {
        // Cargo ends and nobody knocks to say it, so from time to time we look.
        let moment = Timespec { tv_sec: 0, tv_nsec: 50_000_000 };
        while !self.desk.is_over() {
            if !matches!(poll(&mut [PollFd::new(listener, PollFlags::IN)], Some(&moment)), Ok(1..)) {
                continue;
            }
            match listener.accept() {
                // If it goes wrong, whoever knocked hears nobody, and compiles by itself.
                Ok((stream, _)) => drop(scope.spawn(move || self.serve(stream))),
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    }
}

/// A folder where only this user enters, for the socket and the pipes. The name of a socket cannot be long, and a space
/// would end the one of a pipe.
fn short_place() -> Result<TempDir> {
    let usual = std::env::temp_dir();
    let fits = usual.to_str().is_some_and(|path| path.len() < 70 && !path.contains(char::is_whitespace));
    Ok(tempfile::tempdir_in(if fits { usual } else { PathBuf::from("/tmp") })?)
}

/// Lets this program have many files open, if it can.
fn open_many() {
    let mut limit = getrlimit(Resource::Nofile);
    if limit.current.is_some_and(|now| now < FILES) {
        limit.current = Some(limit.maximum.map_or(FILES, |most| most.min(FILES)));
        let _ = setrlimit(Resource::Nofile, limit);
    }
}

/// Some names, and how many more there are.
fn some(names: &[String], most: usize, between: &str) -> String {
    let mut text = names.iter().take(most).cloned().collect::<Vec<_>>().join(between);
    if names.len() > most {
        text.push_str(&format!("{between}and {} more", names.len() - most));
    }
    text
}

impl Crates<'_> {
    /// Runs Cargo, and says what it took. `place` is where the program is that it calls in the place of rustc, and `jobs`
    /// how many it calls at once.
    fn cargo(&self, target: Option<&Path>, place: Option<&Path>, jobs: Option<u32>) -> Result<f64> {
        let select = &self.options.select;
        let mut took = 0.0;
        let kinds: [&[&str]; 2] = [&["build"], &["test", "--no-run"]];
        for words in &kinds[..if self.how.tests { 2 } else { 1 }] {
            let mut command = Command::new("cargo");
            command.args(*words).args(select.which()).args(select.how("--profile")).current_dir(&self.root);
            if let Some(target) = target {
                command.env("CARGO_TARGET_DIR", target).env("CARGO_BUILD_BUILD_DIR", target);
            }
            if let Some(place) = place {
                command.env("RUSTC_WRAPPER", place.join(hand::NAME));
            }
            if let Some(jobs) = jobs {
                command.env("CARGO_BUILD_JOBS", jobs.to_string());
            }
            // Whoever started us does not know of the other machines.
            for name in ["CARGO_MAKEFLAGS", "MAKEFLAGS", "MFLAGS"] {
                command.env_remove(name);
            }
            took += hear(&mut command, self.options.time, self.options.who == Who::Spread)?.1;
        }
        Ok(took)
    }

    /// As somebody without other machines would do it, from nothing.
    fn alone(&self) -> Result<f64> {
        let target = tempfile::tempdir()?;
        self.cargo(Some(target.path()), None, self.how.jobs)
    }

    /// With the others.
    fn shared(&self, report: &mut Report) -> Result<()> {
        let start = Instant::now();
        open_many();
        let place = short_place()?;
        symlink(std::env::current_exe()?, place.path().join(hand::NAME))?;
        let socket = place.path().join(hand::SOCKET);
        let listener = UnixListener::bind(&socket).with_context(|| socket.display().to_string())?;

        let others: Vec<_> = self.machines.iter().filter_map(Other::new).collect();
        let lines: u32 = others.iter().map(Other::lines).sum();
        let all = std::thread::available_parallelism().map_or(1, |all| all.get() as u32);
        let processors = self.how.jobs.unwrap_or(all).max(1);
        let here = self.options.here;
        let rules = Rules { processors, here, least: if here { LEAST } else { Duration::ZERO } };
        let floor = Floor {
            desk: Desk::new(rules),
            needs: &self.needs,
            options: self.options,
            check: self.how.check,
            place: place.path(),
            tally: Mutex::default(),
        };
        if lines == 0 || self.how.check {
            floor.desk.alone();
        }
        let target = self.target.as_ref().map(|target| std::fs::canonicalize(target.path())).transpose()?;
        let left = AtomicU32::new(lines);
        let cargo = std::thread::scope(|scope| {
            scope.spawn(|| floor.door(scope, &listener));
            for other in &others {
                for _ in 0..other.lines() {
                    scope.spawn(|| {
                        floor.line(other);
                        if left.fetch_sub(1, Ordering::Relaxed) == 1 {
                            floor.desk.alone();
                        }
                    });
                }
            }
            // Those that stand still, or wait for another machine, are calls of Cargo too.
            let cargo = self.cargo(target.as_deref(), Some(place.path()), Some(processors + lines));
            floor.desk.over(cargo.is_ok());
            cargo
        });
        self.tell(&floor, &others, report);
        if let Err(why) = cargo {
            let done = Done { said: Some(format!("{why:#}")), ..Default::default() };
            report.parts.push(Part { name: "all of it".to_owned(), machine: "here".to_owned(), done });
        }
        report.fine = report.problems.is_empty() && report.parts.iter().all(|part| part.done.fine);
        report.wall_ms = Some(report.prepare_ms + ms(start));
        Ok(())
    }

    /// Writes down how it went.
    fn tell(&self, floor: &Floor<'_>, others: &[Other], report: &mut Report) {
        let tally = std::mem::take(&mut *floor.tally());
        report.machines.insert("here".to_owned(), Share { work_ms: floor.desk.worked_ms(), ..Default::default() });
        for other in others {
            // What its lines did at the same time counts once.
            let (share, lines) = (other.went().share.clone(), f64::from(other.lines()));
            let (work_ms, way_ms, send_ms) = (share.work_ms / lines, share.way_ms / lines, share.send_ms / lines);
            report.machines.insert(other.machine.name.clone(), Share { work_ms, way_ms, send_ms, ..share });
        }
        for (name, machine, fine) in tally.made {
            if let Some(share) = report.machines.get_mut(&machine) {
                share.parts += 1;
            }
            let said = (!fine).then(|| "the code that it makes is not the same as here".to_owned());
            report.parts.push(Part { name, machine, done: Done { fine, said, ..Default::default() } });
        }
        for (why, names) in tally.stayed {
            report.notes.push(format!("{} stayed here: {why} ({})", names.len(), some(&names, 3, ", ")));
        }
        if !tally.back.is_empty() {
            report.notes.push(some(&tally.back, 10, "\n"));
        }
        let left = floor.desk.left();
        if left > 0 {
            report.problems.push(format!("nobody was left to compare {left} libraries"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_list_ends() {
        let names: Vec<_> = ["a", "b", "c"].map(str::to_owned).into();
        assert_eq!((some(&names, 3, ", "), some(&names, 2, ", ")), ("a, b, c".into(), "a, b, and 1 more".into()));
    }
}
