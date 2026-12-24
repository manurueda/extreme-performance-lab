//! What a multiplexer costs: the same output without one, in tmux and in Zellij, with somebody who looks and without.
//!
//! The terminal outside is always ours and does the same, so the difference is the multiplexer. It is the multiplexer
//! that says when it has read everything, and not the terminal outside.
//!
//! tmux and Zellij are started with sockets and configurations of our own in a folder that goes away. The sessions that
//! somebody has in them are not seen nor touched.

use crate::Size;
use crate::inside::{self, Job, Report, Whose};
use crate::probe::{as_if_alone, be_its_terminal, installed, ourselves, put, short_folder};
use crate::pty::Session;
use crate::recording::Recording;
use crate::rng::Rng;
use crate::signals;
use lab_core::measure::{Measure, Unit};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// How long one of them can take with everything.
const LIMIT: Duration = Duration::from_secs(120);

/// What to do.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// How many times each one is started.
    pub rounds: u32,
    /// How many times the recording is written each time.
    pub times: u32,
    /// Round trips of each kind after that.
    pub round_trips: u32,
    /// For the order.
    pub seed: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mux {
    None,
    Tmux,
    Zellij,
}

impl Mux {
    fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Tmux => "tmux",
            Self::Zellij => "zellij",
        }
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
        let _ = self.stop.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
        // If it did not listen.
        self.whose.end(Duration::from_secs(2));
    }
}

fn run(
    case: &Case,
    folder: &Path,
    recording: &Path,
    size: Size,
    options: &Options,
) -> io::Result<(Report, Option<u64>)> {
    let whose = Whose::from_now_on(&case.program);
    let job = Job {
        recording: recording.to_owned(),
        rounds: options.times,
        own_pace: false,
        round_trips: options.round_trips,
        size,
        settle_ms: 300,
        wait_for_go: false,
        whose: (case.mux != Mux::None).then(|| whose.clone()),
        report: folder.join("report"),
    };
    let path = folder.join("job");
    put(&path, &serde_json::to_vec(&job)?)?;
    let us = ourselves()?;

    let new = || {
        let mut command = Command::new(&case.program);
        as_if_alone(&mut command).current_dir(folder);
        // Zellij keeps things in the folder of its user, and these are not for there.
        if case.mux == Mux::Zellij {
            command.env("HOME", folder).env("ZELLIJ_SOCKET_DIR", folder.join("z"));
            for name in ["XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME", "XDG_RUNTIME_DIR"] {
                command.env_remove(name);
            }
        }
        command
    };
    let mut command = new();
    let mut stop = None;
    match case.mux {
        Mux::None => {
            command.arg("inside").arg(&path);
        }
        Mux::Tmux => {
            let (socket, conf) = (folder.join("s"), folder.join("conf"));
            put(&conf, b"set -g status off\nset -g history-limit 10000\nset -sg escape-time 0\n")?;
            command.arg("-S").arg(&socket).arg("-f").arg(&conf).arg("new-session");
            if !case.seen {
                command.arg("-d");
            }
            command.args(["-x", &size.cols.to_string(), "-y", &size.rows.to_string(), "--"]);
            command.arg(&us).arg("inside").arg(&path);
            let mut kill = new();
            kill.arg("-S").arg(&socket).arg("kill-server");
            stop = Some(kill);
        }
        Mux::Zellij => {
            let (config, layout) = (folder.join("config.kdl"), folder.join("layout.kdl"));
            put(&config, ZELLIJ_CONFIG.as_bytes())?;
            // JSON writes text between quotes as KDL does.
            let (us, path) = (serde_json::to_string(&us)?, serde_json::to_string(&path)?);
            let pane =
                format!("layout {{\n  pane command={us} close_on_exit=true {{\n    args \"inside\" {path}\n  }}\n}}\n");
            put(&layout, pane.as_bytes())?;
            command.arg("--config").arg(&config);
            if case.seen {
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

    let running = stop.map(|stop| Running { stop, whose: &whose });
    let result = if case.seen {
        let mut session = Session::start(&mut command, size)?;
        let (bytes, screen) = be_its_terminal(&session, size, LIMIT)?;
        let report = inside::wait_report(&job.report, Duration::from_secs(1))?;
        session.kill()?;
        match report {
            Some(report) => Ok((report, Some(bytes))),
            None => Err(did_not_answer(&screen.text())),
        }
    } else {
        let output = command.stdin(Stdio::null()).output()?;
        match inside::wait_report(&job.report, LIMIT)? {
            Some(report) => Ok((report, None)),
            None => Err(did_not_answer(&String::from_utf8_lossy(&output.stderr))),
        }
    };
    drop(running);
    result
}

fn did_not_answer(said: &str) -> io::Error {
    let said: String = lab_core::private::scrub(said.lines().find(|line| !line.trim().is_empty()).unwrap_or_default());
    let said: String = said.chars().filter(|letter| !letter.is_control()).take(200).collect();
    io::Error::other(format!("what was inside of it did not answer: {said:?}"))
}

const ZELLIJ_CONFIG: &str = "pane_frames false\nsimplified_ui true\nshow_startup_tips false\nshow_release_notes false\n\
session_serialization false\nmouse_mode false\nscroll_buffer_size 10000\n";
