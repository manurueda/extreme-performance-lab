//! Programs that are not Claude Code: one that runs to its end and is measured from outside, and one that measures by
//! itself and prints what it found out.

use crate::copy::{is_ours, open_log};
use crate::program;
use crate::simulate::Client;
use crate::stop::Stop;
use anyhow::{Context, Result};
use cc_host::Finished;
use lab_core::folder::Mark;
use lab_core::measure::{self, Measure, Unit};
use lab_core::run::Outcome;
use lab_stats::describe::median;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// How many times we start a program that does nothing, to know what starting one costs.
const STARTS: usize = 7;
/// Where a program is that does nothing.
const NOTHING: [&str; 2] = ["/usr/bin/true", "/bin/true"];
/// The most lines that we take from a probe.
const MOST_MEASURES: usize = 100_000;

/// Where a program runs, and with what.
#[derive(Debug, Clone, Copy)]
pub struct Place<'a> {
    /// The folder.
    pub folder: &'a Path,
    /// More variables.
    pub env: &'a BTreeMap<String, String>,
    /// A folder for caches of its own, that are empty. Nothing: it uses those that there are.
    pub cold: Option<&'a Path>,
    /// Our provider, if it starts Claude Code and nobody pays.
    pub simulated: Option<&'a Client>,
}

impl Place<'_> {
    /// A program in this place, without any shell in between. Those of the lab are found even if they are not in the
    /// `PATH`, if they are where this one is.
    pub fn command(&self, words: &[String]) -> Command {
        let mut command = Command::new(words.first().map_or("", String::as_str));
        command.args(words.get(1..).unwrap_or_default()).current_dir(self.folder).stdin(Stdio::null());
        for (name, _) in std::env::vars_os() {
            if is_ours(&name.to_string_lossy()) {
                command.env_remove(name);
            }
        }
        let path = std::env::var_os("PATH").unwrap_or_default();
        let ours = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.to_owned()));
        if let Ok(path) = std::env::join_paths(std::env::split_paths(&path).chain(ours)) {
            command.env("PATH", path);
        }
        if let Some(cold) = self.cold {
            command.envs(caches(cold));
        }
        if let Some(client) = self.simulated {
            client.give(&mut command);
        }
        command.envs(self.env);
        // Whoever starts Claude Code from a command gets it as everybody does here.
        command.env("CLAUDE_CODE_DISABLE_FAST_MODE", "1");
        command
    }
}

/// The file of the program that this starts, found as the system finds it. Nothing if there is none.
pub fn file_of(command: &Command) -> Option<PathBuf> {
    let program = Path::new(command.get_program());
    let good = |path: &PathBuf| path.is_file() && rustix::fs::access(path, rustix::fs::Access::EXEC_OK).is_ok();
    if program.components().count() > 1 || program.is_absolute() {
        let here = command.get_current_dir().unwrap_or(Path::new("."));
        return Some(here.join(program)).filter(good);
    }
    let own = command.get_envs().find(|(name, _)| *name == "PATH").map(|(_, value)| value.map(ToOwned::to_owned));
    let path = own.unwrap_or_else(|| std::env::var_os("PATH"))?;
    std::env::split_paths(&path).map(|folder| folder.join(program)).find(good)
}

/// What programs are, by their content: the name and the beginning of a SHA-256. A program that somebody builds again in
/// the middle of an experiment says the same version and is another one.
#[derive(Debug, Default)]
pub struct Programs(Mutex<BTreeMap<PathBuf, (Mark, String)>>);

impl Programs {
    /// The program that this starts. Nothing if there is none, or if nobody may read it.
    ///
    /// It is read once, and then only looked at. To ask before the first run would bring it into the memory of the
    /// system, so whoever measures how it starts asks afterwards.
    pub fn print(&self, command: &Command) -> Option<String> {
        let path = file_of(command)?;
        let mut file = std::fs::File::open(&path).ok()?;
        let mark = Mark::of(&file).ok()?;
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, print)) = known.get(&path).filter(|(same, _)| *same == mark) {
            return Some(print.clone());
        }
        let hash = lab_core::private::sha256_of(&mut file).ok()?;
        let print = format!("{} {}", path.file_name().unwrap_or_default().to_string_lossy(), &hash[..16]);
        known.insert(path, (mark, print.clone()));
        Some(print)
    }
}

/// The variables that give programs caches of their own in this folder.
pub fn caches(folder: &Path) -> Vec<(&'static str, std::path::PathBuf)> {
    [
        ("XDG_CACHE_HOME", "cache"),
        ("CARGO_HOME", "cargo"),
        ("SCCACHE_DIR", "sccache"),
        ("npm_config_cache", "npm"),
        ("PIP_CACHE_DIR", "pip"),
        ("UV_CACHE_DIR", "uv"),
        ("GOCACHE", "go-build"),
        ("GOMODCACHE", "go-mod"),
    ]
    .map(|(name, inside)| (name, folder.join(inside)))
    .into()
}

/// [`cc_host::measure`], that also ends when somebody says stop.
pub fn measure_until(command: Command, limit: Duration, stop: &Stop) -> io::Result<Finished> {
    std::thread::scope(|scope| {
        let (over, wait) = channel::<()>();
        let measured = cc_host::child::measure_with(command, Some(limit), |pid| {
            let Some(pid) = i32::try_from(pid).ok().and_then(rustix::process::Pid::from_raw) else { return };
            scope.spawn(move || {
                while wait.recv_timeout(Duration::from_millis(50)) == Err(RecvTimeoutError::Timeout) {
                    if stop.asked() {
                        // `over` goes right after somebody has waited for it, so its number is still its own.
                        let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
                        return;
                    }
                }
            });
        });
        drop(over);
        measured
    })
}

/// How a program that has to end with `expect` did.
pub fn outcome(finished: &io::Result<Finished>, expect: i32, stop: &Stop) -> Outcome {
    match finished {
        Err(problem) => Outcome::Failed { why: format!("it cannot be started: {problem}") },
        Ok(one) if one.exit_code == Some(expect) => Outcome::Accepted,
        Ok(one) if one.timed_out => Outcome::TimedOut,
        Ok(one) if one.exit_code.is_none() && stop.asked() => Outcome::Stopped { why: "somebody said stop".to_owned() },
        Ok(one) => {
            let how = one.problem().unwrap_or_else(|| "ended with 0".to_owned());
            Outcome::Rejected { failed: vec![how] }
        }
    }
}

/// What it costs to start a program that does nothing: the median of a few. Nothing if there is no such program.
pub fn start_ms(stop: &Stop) -> Option<f64> {
    let nothing = NOTHING.iter().find(|path| Path::new(path).exists())?;
    let mut all = Vec::with_capacity(STARTS);
    for _ in 0..STARTS {
        let mut command = Command::new(nothing);
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let finished = measure_until(command, Duration::from_secs(10), stop).ok().filter(Finished::ok)?;
        all.push(finished.wall.as_secs_f64() * 1e3);
    }
    median(&all)
}

/// Runs what goes before each repetition, that is not measured. The error says why there is nothing to measure.
pub fn prepare(words: &[String], place: &Place<'_>, log: &Path, limit: Duration, stop: &Stop) -> Result<(), Outcome> {
    if words.is_empty() {
        return Ok(());
    }
    let run = || -> Result<program::Ended> {
        let log = open_log(log)?;
        let ended = program::run(place.command(words), log.try_clone()?, log, limit, stop);
        ended.with_context(|| format!("`{}` cannot be started", words[0]))
    };
    match run() {
        Ok(ended) if ended.how.ok() => Ok(()),
        Ok(ended) if ended.how == program::How::Stopped => {
            Err(Outcome::Stopped { why: "somebody said stop".to_owned() })
        }
        Ok(ended) => Err(Outcome::Failed { why: format!("what goes before each repetition {}", ended.how) }),
        Err(problem) => Err(Outcome::Failed { why: format!("{problem:#}") }),
    }
}

/// Runs a program once and says how it ended and what it cost. What it prints goes to files in `folder`.
///
/// `wall_ms` is all the time, and `own_ms` is without what it takes to start a program that does nothing.
pub fn once(
    words: &[String],
    expect: i32,
    place: &Place<'_>,
    folder: &Path,
    limit: Duration,
    stop: &Stop,
) -> Result<(Outcome, Measure)> {
    let mut measure = Measure::new("bench.command");
    let start = start_ms(stop);
    let mut command = place.command(words);
    command.stdout(open_log(&folder.join("stdout.txt"))?).stderr(open_log(&folder.join("stderr.txt"))?);
    let finished = measure_until(command, limit, stop);
    let outcome = outcome(&finished, expect, stop);
    match (&outcome, finished) {
        (Outcome::Accepted, Ok(finished)) => {
            // Whatever it had to end with is as good as 0.
            Finished { exit_code: Some(0), ..finished.clone() }.record(&mut measure);
            measure.sample("page_faults", Unit::Count, finished.page_faults as f64);
            if let Some(start) = start {
                measure.sample("start_ms", Unit::Ms, start);
                measure.sample("own_ms", Unit::Ms, (finished.wall.as_secs_f64() * 1e3 - start).max(0.0));
            }
        }
        (other, _) => measure.failed(other.word()),
    }
    Ok((outcome, measure))
}

/// Runs a probe and takes what it prints. It ends with 1 if its answer is no, and that is an answer that counts against
/// it.
pub fn probe(
    words: &[String],
    place: &Place<'_>,
    folder: &Path,
    limit: Duration,
    stop: &Stop,
) -> Result<(Outcome, Vec<Measure>)> {
    let printed = folder.join("stdout.txt");
    let mut command = place.command(words);
    command.stdout(open_log(&printed)?).stderr(open_log(&folder.join("stderr.txt"))?);
    let mut outcome = outcome(&measure_until(command, limit, stop), 0, stop);
    let (measures, others) = read(&printed)?;
    if outcome.accepted() && measures.is_empty() {
        let why = match others {
            0 => "it printed nothing".to_owned(),
            lines => format!("none of the {lines} lines that it printed is a measure"),
        };
        outcome = Outcome::Failed { why };
    }
    Ok((outcome, measures))
}

/// The measures that have all of these labels.
pub fn select(measures: Vec<Measure>, labels: &BTreeMap<String, String>) -> Vec<Measure> {
    let has = |one: &Measure| labels.iter().all(|(name, value)| one.labels.get(name) == Some(value));
    measures.into_iter().filter(has).collect()
}

/// The measures that a program printed, and how many lines are something else.
fn read(path: &Path) -> Result<(Vec<Measure>, usize)> {
    let (lines, broken) = lab_core::jsonl::read_all::<serde_json::Value>(path)?;
    let all = lines.len();
    let good = lines.into_iter().filter_map(|line| serde_json::from_value::<Measure>(line).ok());
    let measures: Vec<_> = good.filter(|one| one.v <= measure::VERSION).take(MOST_MEASURES).collect();
    let others = all - measures.len() + broken as usize;
    Ok((measures, others))
}

/// One number for each metric of these measures: the median of its samples.
///
/// A metric that only one measure has goes by its name. If several have it, what tells them apart goes behind, as in
/// `wall_ms{shell=zsh}`, so that nobody mixes them.
pub fn numbers(measures: &[Measure]) -> BTreeMap<String, f64> {
    let mut having: BTreeMap<&str, Vec<(&Measure, f64)>> = BTreeMap::new();
    for one in measures {
        for (name, series) in &one.metrics {
            let finite: Vec<f64> = series.samples.iter().copied().filter(|sample| sample.is_finite()).collect();
            if let Some(median) = median(&finite) {
                having.entry(name).or_default().push((one, median));
            }
        }
    }
    let mut numbers = BTreeMap::new();
    for (name, all) in having {
        for (measure, value) in &all {
            let labels = measure.labels.iter().map(|(label, value)| format!("{label}={value}"));
            // Two probes can have the same labels, or none.
            let several = all.iter().any(|(other, _)| other.probe != measure.probe);
            let probe = several.then(|| format!("probe={}", measure.probe));
            let apart: Vec<_> = probe.into_iter().chain(labels).collect();
            let key = if all.len() == 1 { name.to_owned() } else { format!("{name}{{{}}}", apart.join(",")) };
            numbers.insert(key, *value);
        }
    }
    numbers
}

/// How many of the tries of some probes failed, from 0 to 1. Nothing if none did.
pub fn failed_ratio(measures: &[Measure]) -> Option<f64> {
    let failed: u64 = measures.iter().flat_map(|one| one.failures.values()).sum();
    // The metrics of one measure are of the same tries.
    let good = |one: &Measure| one.metrics.values().map(|series| series.samples.len()).max().unwrap_or(0) as u64;
    let good: u64 = measures.iter().map(good).sum();
    (failed > 0).then(|| failed as f64 / (failed + good) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(all: &[&str]) -> Vec<String> {
        all.iter().map(|word| (*word).to_owned()).collect()
    }

    fn with(probe: &str, label: &str, samples: &[f64]) -> Measure {
        let mut measure = Measure::new(probe).label("shell", label);
        samples.iter().for_each(|sample| measure.sample("wall_ms", Unit::Ms, *sample));
        measure
    }

    #[test]
    fn a_metric_that_several_have_says_whose_it_is() {
        let mut one = with("term.shell", "zsh", &[1.0, 9.0, 2.0]);
        one.sample("start_ms", Unit::Ms, 5.0);
        let both = numbers(&[one.clone(), with("term.shell", "sh", &[4.0, f64::NAN])]);
        let wanted = [("start_ms", 5.0), ("wall_ms{shell=sh}", 4.0), ("wall_ms{shell=zsh}", 2.0)];
        assert_eq!(both, wanted.map(|(name, value)| (name.to_owned(), value)).into());
        assert_eq!(numbers(&[one]).keys().collect::<Vec<_>>(), ["start_ms", "wall_ms"]);
        let probes = numbers(&[with("a", "sh", &[1.0]), with("b", "sh", &[2.0])]);
        assert_eq!(probes.keys().collect::<Vec<_>>(), ["wall_ms{probe=a,shell=sh}", "wall_ms{probe=b,shell=sh}"]);
    }

    #[test]
    fn an_arm_can_be_one_of_the_things_that_a_probe_compares() {
        let both = vec![with("term.mux", "tmux", &[1.0]), with("term.mux", "none", &[4.0])];
        let labels = |value: &str| BTreeMap::from([("shell".to_owned(), value.to_owned())]);
        let one = select(both.clone(), &labels("none"));
        assert_eq!(numbers(&one), BTreeMap::from([("wall_ms".to_owned(), 4.0)]));
        assert!(select(both.clone(), &labels("zellij")).is_empty());
        assert_eq!(select(both.clone(), &BTreeMap::new()), both);
    }

    #[test]
    fn tries_that_failed_are_said() {
        let mut one = with("net.tls", "sh", &[1.0]);
        assert_eq!(failed_ratio(std::slice::from_ref(&one)), None);
        one.failed("timed out");
        one.failed("timed out");
        assert_eq!(failed_ratio(&[one, with("net.tls", "zsh", &[2.0])]), Some(0.5));
    }

    #[test]
    fn a_program_is_measured_and_its_end_is_what_somebody_wants() {
        let folder = tempfile::tempdir().unwrap();
        let env = BTreeMap::from([("GREETING".to_owned(), "hello".to_owned())]);
        let place = Place { folder: folder.path(), env: &env, cold: None, simulated: None };
        let long = Duration::from_secs(60);
        let run = |script: &str, expect, limit, stop: &Stop| {
            once(&words(&["sh", "-c", script]), expect, &place, folder.path(), limit, stop).unwrap()
        };
        let stop = Stop::default();
        let (outcome, measure) = run("echo $GREETING; exit 3", 3, long, &stop);
        assert_eq!(outcome, Outcome::Accepted);
        let numbers = numbers(&[measure]);
        assert!(numbers["wall_ms"] > 0.0 && numbers["own_ms"] < numbers["wall_ms"], "{numbers:?}");
        assert_eq!(std::fs::read_to_string(folder.path().join("stdout.txt")).unwrap(), "hello\n");
        let (outcome, measure) = run("exit 4", 0, long, &stop);
        assert_eq!(outcome, Outcome::Rejected { failed: vec!["ended with 4".to_owned()] });
        assert!(measure.metrics.is_empty() && measure.failures["rejected"] == 1);
        assert_eq!(run("sleep 60", 0, Duration::from_millis(100), &stop).0, Outcome::TimedOut);
        let gone = once(&words(&["no-such-program"]), 0, &place, folder.path(), long, &stop).unwrap().0;
        assert!(matches!(gone, Outcome::Failed { .. }));
        stop.ask();
        assert!(matches!(run("sleep 60", 0, long, &stop).0, Outcome::Stopped { .. }));
    }

    #[test]
    fn a_program_that_is_built_again_is_another_one() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let place = |env| Place { folder: folder.path(), env, cold: None, simulated: None };
        let make = |name: &str, text: &str| {
            let path = folder.path().join(name);
            // Another file with the same name, as a compiler leaves it.
            let _ = std::fs::remove_file(&path);
            std::fs::write(&path, text).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        make("tool", "#!/bin/sh\necho 1\n");
        let programs = Programs::default();
        let nothing = BTreeMap::new();
        let print = |word: &str| programs.print(&place(&nothing).command(&words(&[word])));
        let first = print("./tool").unwrap();
        assert!(first.starts_with("tool ") && first.len() == "tool ".len() + 16, "{first}");
        assert_eq!(print("./tool").as_deref(), Some(first.as_str()));
        assert_eq!(print(folder.path().join("tool").to_str().unwrap()).as_deref(), Some(first.as_str()));
        make("tool", "#!/bin/sh\necho 2\n");
        assert_ne!(print("./tool").unwrap(), first);
        // Found as the system finds it, with the `PATH` of whoever is started.
        assert!(print("sh").unwrap().starts_with("sh "));
        let own = BTreeMap::from([("PATH".to_owned(), folder.path().to_str().unwrap().to_owned())]);
        let find = |word: &str| programs.print(&place(&own).command(&words(&[word])));
        assert_eq!(find("tool"), print("./tool"));
        assert_eq!((find("sh"), print("no-such-program"), print("./missing")), (None, None, None));
    }

    #[test]
    fn a_cold_program_has_caches_of_its_own() {
        let folder = tempfile::tempdir().unwrap();
        let cold = folder.path().join("cold");
        let place = Place { folder: folder.path(), env: &BTreeMap::new(), cold: Some(&cold), simulated: None };
        let script = words(&["sh", "-c", "printf %s \"$CARGO_HOME\""]);
        let long = Duration::from_secs(60);
        once(&script, 0, &place, folder.path(), long, &Stop::default()).unwrap();
        let said = std::fs::read_to_string(folder.path().join("stdout.txt")).unwrap();
        assert_eq!(Path::new(&said), cold.join("cargo"));
    }

    #[test]
    fn a_probe_that_prints_no_measure_failed() {
        let folder = tempfile::tempdir().unwrap();
        let env = BTreeMap::new();
        let place = Place { folder: folder.path(), env: &env, cold: None, simulated: None };
        let long = Duration::from_secs(60);
        let run = |script: &str| {
            let _ = std::fs::remove_file(folder.path().join("stdout.txt"));
            probe(&words(&["sh", "-c", script]), &place, folder.path(), long, &Stop::default()).unwrap()
        };
        let line = serde_json::to_string(&with("a.b", "zsh", &[1.0])).unwrap();
        let (outcome, measures) = run(&format!("echo looking; echo '{line}'"));
        assert_eq!((outcome, measures.len()), (Outcome::Accepted, 1));
        let (outcome, _) = run("echo one; echo two");
        assert!(matches!(outcome, Outcome::Failed { why } if why.contains("2 lines")));
        assert!(matches!(run(&format!("echo '{line}'; exit 1")).0, Outcome::Rejected { .. }));
    }
}
