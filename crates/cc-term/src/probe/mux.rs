//! What a multiplexer costs: the same output without one, in tmux and in Zellij, with somebody who looks and without.
//!
//! The terminal outside is always ours and does the same, so the difference is the multiplexer. It is the multiplexer
//! that says when it has read everything, and not the terminal outside.
//!
//! tmux and Zellij are started with sockets and configurations of our own in a folder that goes away. The sessions that
//! somebody has in them are not seen nor touched.

use crate::Size;
use crate::inside::{self, Job, Report, Whose};
use crate::probe::{as_if_alone, installed, ourselves, put, short_folder};
use crate::pty::Session;
use crate::recording::Recording;
use crate::rng::Rng;
use crate::screen::Screen;
use crate::signals;
use lab_core::measure::{Measure, Unit};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// How long a multiplexer has to end when it is asked to.
const STOP: Duration = Duration::from_secs(3);

/// How long we read what is on its way when it is over.
const LAST_WORDS: Duration = Duration::from_millis(500);

/// What to do.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// How many times each one is started.
    pub rounds: u32,
    /// How many times the recording is written each time.
    pub times: u32,
    /// Round trips of each kind after that.
    pub round_trips: u32,
    /// How long each start can take with everything. One that takes longer is ended and counted as a failure. If a case
    /// has only failed, it is not started again.
    pub limit: Duration,
    /// For the order.
    pub seed: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mux {
    None,
    Tmux,
    Zellij,
}

impl Mux {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Tmux => "tmux",
            Self::Zellij => "zellij",
        }
    }

    /// How it is started with our program inside, that takes its job from `path`, and how it is told to end. All that it
    /// needs is in `folder`.
    pub(crate) fn commands(
        self,
        program: &Path,
        folder: &Path,
        path: &Path,
        size: Size,
        seen: bool,
    ) -> io::Result<(Command, Option<Command>)> {
        let us = ourselves()?;
        let new = || {
            let mut command = Command::new(program);
            as_if_alone(&mut command).current_dir(folder);
            // Zellij keeps things in the folder of its user, and these are not for there.
            if self == Self::Zellij {
                command.env("HOME", folder).env("ZELLIJ_SOCKET_DIR", folder.join("z"));
                for name in ["XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME", "XDG_RUNTIME_DIR"] {
                    command.env_remove(name);
                }
            }
            command
        };
        let mut command = new();
        let mut stop = None;
        match self {
            Self::None => {
                command.arg("inside").arg(path);
            }
            Self::Tmux => {
                let (socket, conf) = (folder.join("s"), folder.join("conf"));
                put(&conf, b"set -g status off\nset -g history-limit 10000\nset -sg escape-time 0\n")?;
                command.arg("-S").arg(&socket).arg("-f").arg(&conf).arg("new-session");
                if !seen {
                    command.arg("-d");
                }
                command.args(["-x", &size.cols.to_string(), "-y", &size.rows.to_string(), "--"]);
                command.arg(&us).arg("inside").arg(path);
                let mut kill = new();
                kill.arg("-S").arg(&socket).arg("kill-server");
                stop = Some(kill);
            }
            Self::Zellij => {
                // Without `--config`: with it, Zellij 0.46.2 takes a folder without anything of it for a first time,
                // shows its welcome and does not open the layout, so our program never starts.
                let layout = folder.join("layout.kdl");
                // JSON writes text between quotes as KDL does.
                let (us, path) = (serde_json::to_string(&us)?, serde_json::to_string(path)?);
                let pane = format!(
                    "layout {{\n  pane command={us} close_on_exit=true {{\n    args \"inside\" {path}\n  }}\n}}\n"
                );
                put(&layout, pane.as_bytes())?;
                if seen {
                    command.args(["--session", "cc-term"]).arg("--new-session-with-layout").arg(&layout);
                } else {
                    command.args(["attach", "--create-background", "cc-term"]);
                    command.args(["options", "--default-layout"]).arg(&layout);
                }
                let mut kill = new();
                kill.args(["kill-session", "cc-term"]);
                stop = Some(kill);
            }
        }
        Ok((command, stop))
    }
}

/// Asks a multiplexer to end. Asking can hang too, so it does not wait for long.
pub(crate) fn tell_to_end(stop: &mut Command) {
    if let Ok(mut session) = Session::start(stop, Size::USUAL) {
        let _ = session.wait_within(STOP);
        let _ = session.kill();
    }
}

struct Case {
    mux: Mux,
    seen: bool,
    program: PathBuf,
    measure: Measure,
    latency: Vec<Measure>,
}

/// Measures those that are installed. The second thing that it gives is what is not.
pub fn measure(recording: &Recording, options: &Options) -> io::Result<(Vec<Measure>, Vec<String>)> {
    let folder = short_folder()?;
    let path = folder.path().join("output.cast");
    let mut bytes = Vec::new();
    recording.write(&mut bytes)?;
    put(&path, &bytes)?;

    let (mut cases, mut missing) = (Vec::new(), Vec::new());
    for (mux, seen) in
        [(Mux::None, true), (Mux::Tmux, true), (Mux::Tmux, false), (Mux::Zellij, true), (Mux::Zellij, false)]
    {
        let program = if mux == Mux::None { Some(ourselves()?) } else { installed(mux.name()) };
        let Some(program) = program else {
            if seen {
                missing.push(mux.name().to_owned());
            }
            continue;
        };
        let measure =
            Measure::new("term.mux").label("mux", mux.name()).label("session", if seen { "seen" } else { "hidden" });
        cases.push(Case { mux, seen, program, measure, latency: Vec::new() });
    }

    let mut rng = Rng::new(options.seed);
    let mut order: Vec<usize> = (0..cases.len()).collect();
    for round in 0..options.rounds {
        rng.shuffle(&mut order);
        for at in &order {
            if signals::stopped().is_some() {
                break;
            }
            // What did not work once with all that time does not get it again.
            if !cases[*at].measure.failures.is_empty() && cases[*at].measure.metrics.is_empty() {
                continue;
            }
            let folder = folder.path().join(format!("{round}-{at}"));
            std::fs::create_dir(&folder)?;
            let case = &mut cases[*at];
            match run(case, &folder, &path, recording.size, options) {
                Ok((report, outside)) => write_down(case, &report, outside, recording.size),
                Err(problem) => case.measure.failed(problem.to_string()),
            }
        }
    }
    let mut measures = Vec::new();
    for mut case in cases {
        case.measure.notes.push(format!("Order drawn with the seed {}.", options.seed));
        measures.push(case.measure);
        measures.extend(case.latency);
    }
    Ok((measures, missing))
}

fn write_down(case: &mut Case, report: &Report, outside: Option<u64>, size: Size) {
    if let Some(problem) = &report.error {
        case.measure.failed(problem.clone());
        return;
    }
    let had = report.size.clone().unwrap_or_else(|| "no size".into());
    if had != size.to_string() {
        let note = format!("Inside it had {had} and not {size}, so it is not the same work as in the others.");
        if !case.measure.notes.contains(&note) {
            case.measure.notes.push(note);
        }
    }
    for time in &report.rounds_ms {
        case.measure.sample("drain_ms", Unit::Ms, *time);
        case.measure.sample("throughput_bytes_per_s", Unit::BytesPerSecond, report.bytes as f64 / (time / 1e3));
    }
    if let Some(bytes) = outside {
        case.measure.sample("outside_bytes", Unit::Bytes, bytes as f64);
    }
    if let Some(time) = report.cpu_ms {
        case.measure.sample("mux_cpu_ms", Unit::Ms, time);
    }
    if let Some(memory) = report.memory_after {
        case.measure.sample("mux_memory_bytes", Unit::Bytes, memory as f64);
    }
    for one in &report.latency {
        let mut one = one.clone();
        one.probe = "term.mux.latency".into();
        one.labels.extend(case.measure.labels.clone());
        crate::report::join(&mut case.latency, one);
    }
}

/// Ends a multiplexer whatever happens, with everybody that is in it.
struct Running<'a> {
    stop: Command,
    whose: &'a Whose,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        tell_to_end(&mut self.stop);
        // Whoever does not listen is ended by its number.
        self.whose.end(Duration::from_secs(1));
    }
}

/// Is the terminal of a session until its program ends, `is_enough` says so, or `goes_on` does not any more. It says
/// whether it was one of the first two, how many bytes came out, and what its screen has. Then nobody of its session is
/// left.
///
/// It does not wait until its output is closed: a server that it leaves behind can keep that open for ever.
pub(crate) fn run_until(
    session: &mut Session,
    goes_on: impl Fn() -> bool,
    mut is_enough: impl FnMut() -> bool,
) -> io::Result<(bool, u64, String)> {
    let mut screen = Screen::new(session.size());
    let mut piece = vec![0; 1 << 16];
    let (mut bytes, mut last) = (0, None);
    while goes_on() {
        let count = session.read_within(&mut piece, Duration::from_millis(10))?;
        if let Some(count) = count {
            bytes += count as u64;
            screen.feed(&piece[..count]);
            let answers = screen.take_answers();
            if !answers.is_empty() {
                // It may have ended, and nobody reads it any more.
                let _ = session.write_all(&answers);
            }
        }
        // What is on its way when it is over still comes, but not for long.
        if last.is_none() && (is_enough() || session.try_wait()?.is_some()) {
            last = Some(Instant::now());
        }
        if last.is_some_and(|last| count == Some(0) || last.elapsed() > LAST_WORDS) {
            break;
        }
        if count == Some(0) {
            // Nobody has the terminal open, and the program has not ended.
            signals::pause(Duration::from_millis(5));
        }
    }
    session.kill()?;
    Ok((last.is_some(), bytes, screen.text()))
}

fn run(
    case: &mut Case,
    folder: &Path,
    recording: &Path,
    size: Size,
    options: &Options,
) -> io::Result<(Report, Option<u64>)> {
    let whose = Whose::with(&case.program, folder);
    let job = Job {
        rounds: options.times,
        round_trips: options.round_trips,
        settle_ms: 300,
        whose: (case.mux != Mux::None).then(|| whose.clone()),
        ..Job::new(recording.to_owned(), size, folder.join("report"))
    };
    let path = folder.join("job");
    put(&path, &serde_json::to_vec(&job)?)?;
    let (mut command, stop) = case.mux.commands(&case.program, folder, &path, size, case.seen)?;
    let running = stop.map(|stop| Running { stop, whose: &whose });
    let end = Instant::now() + options.limit;
    let has_report = || job.report.exists();
    // Whoever nobody sees leaves the session behind and ends. The report comes from there.
    let is_enough = || case.seen && has_report();
    let goes_on = || Instant::now() < end && signals::stopped().is_none();
    let (in_time, bytes, said) = run_until(&mut Session::start(&mut command, size)?, goes_on, is_enough)?;
    // Whoever is seen has ended with its program, so there is nothing more to wait for.
    let wait = match (in_time, case.seen) {
        (false, _) => Duration::ZERO,
        (true, true) => LAST_WORDS.min(end.saturating_duration_since(Instant::now())),
        (true, false) => end.saturating_duration_since(Instant::now()),
    };
    let report = inside::wait_report(&job.report, wait)?;
    let is_late = Instant::now() >= end;
    drop(running);
    match report {
        Some(report) => Ok((report, case.seen.then_some(bytes))),
        None if is_late => {
            if !said.trim().is_empty() {
                case.measure.notes.push(format!("When it was ended it said: {:?}", some_of(&said)));
            }
            Err(io::Error::new(io::ErrorKind::TimedOut, format!("it did not end in {} s", options.limit.as_secs_f64())))
        }
        None => Err(did_not_answer(&said)),
    }
}

pub(crate) fn did_not_answer(said: &str) -> io::Error {
    io::Error::other(format!("what was inside of it did not answer: {:?}", some_of(said)))
}

/// The first lines of a screen that say something, without anything private.
fn some_of(said: &str) -> String {
    let lines: Vec<&str> = said.lines().map(str::trim).filter(|line| !line.is_empty()).take(3).collect();
    lab_core::private::scrub(&lines.join(" / ")).chars().filter(|letter| !letter.is_control()).take(300).collect()
}
