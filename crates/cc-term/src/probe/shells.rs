//! How long each shell takes to start, do nothing and end.
//!
//! All of them take turns in an order that is drawn for each round, so that whatever happens on the machine in the
//! meantime happens to all of them. To start any program costs something, so there is one round trip of a program without
//! any shell in each round, and what is left without it is what the shell costs.

use crate::Size;
use crate::inside::millis;
use crate::probe::installed;
use crate::pty::Session;
use crate::rng::Rng;
use crate::signals;
use lab_core::measure::{Measure, Unit};
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process, waitid};
use std::io;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// A shell that takes longer than this has something else to do.
const LIMIT: Duration = Duration::from_secs(20);

/// What to do.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// Rounds that do not count, to have everything in memory.
    pub warmup: u32,
    /// Rounds that count.
    pub rounds: u32,
    /// Also as it starts for a person, with all their configuration.
    pub interactive: bool,
    /// For the order.
    pub seed: u64,
}

/// A way to start a shell.
#[derive(Debug, Clone)]
struct Way {
    /// How it is written.
    name: String,
    program: PathBuf,
    args: &'static [&'static str],
    /// For a person: in a terminal.
    interactive: bool,
}

/// What the shell of a person is told. Without the zero it would end with what the last line of their configuration gave,
/// and that is often a condition that is not true.
const LEAVE: [&str; 3] = ["-i", "-c", "exit 0"];

const WAYS: [(&str, &[&str], bool); 12] = [
    ("zsh", &["-c", "true"], false),
    ("zsh", &["-f", "-c", "true"], false),
    ("bash", &["-c", "true"], false),
    ("bash", &["--noprofile", "--norc", "-c", "true"], false),
    ("dash", &["-c", "true"], false),
    ("fish", &["-c", "true"], false),
    ("fish", &["-N", "-c", "true"], false),
    ("nu", &["-c", "ignore"], false),
    ("nu", &["-n", "-c", "ignore"], false),
    ("zsh", &LEAVE, true),
    ("bash", &LEAVE, true),
    ("fish", &LEAVE, true),
];

/// Measures all that are installed. The second thing that it gives is what is not.
pub fn measure(options: &Options) -> io::Result<(Vec<Measure>, Vec<String>)> {
    let direct = ["/usr/bin/true", "/bin/true"].into_iter().map(PathBuf::from).find(|path| path.is_file());
    let direct = direct.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "there is no program `true` here"))?;
    let mut ways = vec![Way { name: "no shell".into(), program: direct, args: &[], interactive: false }];
    let mut missing: Vec<String> = Vec::new();
    for (shell, args, interactive) in WAYS.into_iter().filter(|way| options.interactive || !way.2) {
        match installed(shell) {
            Some(program) => ways.push(Way { name: format!("{shell} {}", args.join(" ")), program, args, interactive }),
            None if !missing.iter().any(|one| one == shell) => missing.push(shell.to_owned()),
            None => {}
        }
    }

    let mut measures: Vec<Measure> =
        ways.iter().map(|way| Measure::new("term.shells").label("shell", way.name.clone())).collect();
    let mut rng = Rng::new(options.seed);
    let mut order: Vec<usize> = (0..ways.len()).collect();
    for round in 0..options.warmup.saturating_add(options.rounds) {
        rng.shuffle(&mut order);
        let mut times: Vec<Option<f64>> = vec![None; ways.len()];
        for at in &order {
            if signals::stopped().is_some() {
                break;
            }
            let ended = if ways[*at].interactive { start_for_a_person(&ways[*at]) } else { start(&ways[*at]) };
            if round < options.warmup {
                continue;
            }
            match ended {
                Ok(ended) => {
                    times[*at] = Some(ended.wall);
                    let measure = &mut measures[*at];
                    measure.sample("wall_ms", Unit::Ms, ended.wall);
                    if let Some((user, system, memory)) = ended.used {
                        measure.sample("user_ms", Unit::Ms, user);
                        measure.sample("system_ms", Unit::Ms, system);
                        // On Linux a new program begins with the most that we had, and these have less than that.
                        if cfg!(target_os = "macos") {
                            measure.sample("max_rss_bytes", Unit::Bytes, memory);
                        }
                    }
                }
                Err(problem) => measures[*at].failed(problem.to_string()),
            }
        }
        if signals::stopped().is_some() {
            break;
        }
        // Against the program without a shell of the same round, which is the first one of the list.
        for (at, time) in times.iter().enumerate().skip(1) {
            if let (Some(time), Some(nothing), false) = (time, times[0], ways[at].interactive) {
                measures[at].sample("over_direct_ms", Unit::Ms, time - nothing);
            }
        }
    }
    for (measure, way) in measures.iter_mut().zip(&ways) {
        if way.interactive {
            measure.notes.push("In a terminal of ours, with your configuration. The first prompt is not drawn.".into());
        }
        measure.notes.push(format!("Order drawn with the seed {}.", options.seed));
    }
    Ok((measures, missing))
}

struct Ended {
    wall: f64,
    /// Time of the program, time of the system for it, and the most memory that it had.
    used: Option<(f64, f64, f64)>,
}

fn command(way: &Way) -> Command {
    let mut command = Command::new(&way.program);
    // These say which file to read at the start, and would make a clean start one that is not.
    command.args(way.args).env_remove("BASH_ENV").env_remove("ENV").env("TERM", "xterm-256color");
    command
}

fn start(way: &Way) -> io::Result<Ended> {
    let mut command = command(way);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let guard = Guard::new();
    let start = Instant::now();
    let child = command.spawn()?;
    let pid = Pid::from_child(&child);
    guard.watch(pid);
    loop {
        // It is still there after this, so nobody else has its number when the guard kills it.
        match waitid(WaitId::Pid(pid), WaitIdOptions::EXITED | WaitIdOptions::NOWAIT) {
            Ok(_) => break,
            Err(rustix::io::Errno::INTR) => {}
            Err(problem) => return Err(problem.into()),
        }
    }
    let wall = millis(start.elapsed());
    let too_long = guard.release();
    let (status, usage) = take(pid)?;
    if too_long {
        return Err(io::Error::new(io::ErrorKind::TimedOut, format!("it did not end in {} s", LIMIT.as_secs())));
    }
    if !(libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0) {
        return Err(io::Error::other(format!("it ended with {}", how(status))));
    }
    Ok(Ended { wall, used: Some(usage) })
}

fn how(status: i32) -> String {
    if libc::WIFEXITED(status) {
        format!("the code {}", libc::WEXITSTATUS(status))
    } else {
        format!("the signal {}", libc::WTERMSIG(status))
    }
}

/// Takes away a child that has ended, and says what it used.
fn take(pid: Pid) -> io::Result<(i32, (f64, f64, f64))> {
    let mut status = 0;
    // SAFETY: it is only numbers, and all of them may be zero.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    loop {
        // SAFETY: both pointers are to variables of ours of the type that the call writes.
        let taken = unsafe { libc::wait4(pid.as_raw_nonzero().get(), &raw mut status, 0, &raw mut usage) };
        if taken > 0 {
            break;
        }
        let problem = io::Error::last_os_error();
        if problem.kind() != io::ErrorKind::Interrupted {
            return Err(problem);
        }
    }
    let time = |time: libc::timeval| time.tv_sec as f64 * 1e3 + time.tv_usec as f64 / 1e3;
    // Bytes on a Mac, and KiB on Linux.
    let unit = if cfg!(target_os = "macos") { 1.0 } else { 1024.0 };
    Ok((status, (time(usage.ru_utime), time(usage.ru_stime), usage.ru_maxrss as f64 * unit)))
}

/// Kills a program that takes too long.
struct Guard(Arc<(Mutex<Watched>, Condvar)>);

#[derive(Default)]
struct Watched {
    program: Option<Pid>,
    is_over: bool,
    was_killed: bool,
}

impl Guard {
    /// Ready before the clock starts, so that it is not in the time of anybody.
    fn new() -> Self {
        let shared: Arc<(Mutex<Watched>, Condvar)> = Arc::default();
        let theirs = Arc::clone(&shared);
        std::thread::spawn(move || {
            let (state, changed) = &*theirs;
            let guard = state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let waited = changed.wait_timeout_while(guard, LIMIT, |state| !state.is_over);
            let (mut state, _) = waited.unwrap_or_else(|poisoned| poisoned.into_inner());
            if let (Some(pid), false) = (state.program, state.is_over) {
                state.was_killed = true;
                let _ = kill_process(pid, Signal::KILL);
            }
        });
        Self(shared)
    }

    fn watch(&self, pid: Pid) {
        self.0.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).program = Some(pid);
    }

    /// It has ended. Whether it was killed.
    fn release(&self) -> bool {
        let mut state = self.0.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        state.is_over = true;
        self.0.1.notify_all();
        state.was_killed
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.release();
    }
}

fn start_for_a_person(way: &Way) -> io::Result<Ended> {
    let start = Instant::now();
    let mut session = Session::start(&mut command(way), Size::USUAL)?;
    super::be_its_terminal(&session, Size::USUAL, LIMIT)?;
    let status = session.wait_within(Duration::from_secs(1))?;
    let wall = millis(start.elapsed());
    match status {
        Some(status) if status.success() => Ok(Ended { wall, used: None }),
        Some(status) => Err(io::Error::other(format!("it ended with {status}"))),
        None => Err(io::Error::new(io::ErrorKind::TimedOut, format!("it did not end in {} s", LIMIT.as_secs()))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn way(args: &'static [&'static str]) -> Way {
        Way { name: "sh".into(), program: "/bin/sh".into(), args, interactive: false }
    }

    #[test]
    fn a_shell_that_works_is_seen_working() {
        let nothing = start(&way(&["-c", ":"])).unwrap();
        let work = start(&way(&["-c", "i=0; while [ $i -lt 200000 ]; do i=$((i+1)); done"])).unwrap();
        assert!(work.wall > nothing.wall);
        let (user, system, memory) = work.used.unwrap();
        assert!(user + system > 5.0 && user + system < work.wall * 1.5 + 50.0, "{user} {system} {}", work.wall);
        assert!((100e3..1e9).contains(&memory), "{memory}");
    }

    #[test]
    fn a_shell_that_fails_is_not_a_fast_shell() {
        assert_eq!(start(&way(&["-c", "exit 3"])).err().unwrap().to_string(), "it ended with the code 3");
        assert_eq!(start(&way(&["-c", "kill -9 $$"])).err().unwrap().to_string(), "it ended with the signal 9");
    }

    #[test]
    fn a_configuration_that_ends_with_something_false_is_no_failure() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("rc");
        std::fs::write(&file, "false\n").unwrap();
        let file: &str = Box::leak(file.to_str().unwrap().into());
        let args: Vec<&str> = ["--rcfile", file].into_iter().chain(LEAVE).collect();
        let bash = installed("bash").unwrap();
        start_for_a_person(&Way { name: "bash".into(), program: bash, args: args.leak(), interactive: true }).unwrap();
    }

    #[test]
    fn all_take_turns_and_those_that_are_not_there_are_said() {
        let options = Options { warmup: 1, rounds: 3, interactive: true, seed: 1 };
        let (measures, missing) = measure(&options).unwrap();
        assert_eq!(measures[0].labels["shell"], "no shell");
        assert!(!measures[0].metrics.contains_key("over_direct_ms"));
        // Bash is on every machine that runs this.
        let bash = measures.iter().find(|one| one.labels["shell"] == "bash --noprofile --norc -c true").unwrap();
        assert!(bash.failures.is_empty(), "{bash:?}");
        for metric in ["wall_ms", "over_direct_ms", "user_ms"] {
            assert_eq!(bash.metrics[metric].samples.len(), 3, "{metric}");
        }
        let person = measures.iter().find(|one| one.labels["shell"] == "bash -i -c exit 0").unwrap();
        assert!(person.metrics["wall_ms"].samples.len() == 3, "{person:?}");
        for shell in ["zsh", "dash", "fish", "nu"] {
            let is_there = measures.iter().any(|one| one.labels["shell"].starts_with(&format!("{shell} ")));
            assert_ne!(is_there, missing.iter().any(|one| one == shell), "{shell}");
        }
    }
}
