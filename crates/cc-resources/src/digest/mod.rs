//! A short answer from a long log.
//!
//! The whole log goes to a file, and what is printed is what somebody has to know: the errors with their place, the tests
//! that failed, how it ended, and where the rest is. A failure is never hidden: if the command ends badly and we do not
//! understand why, the end of the log is printed as it is.

mod parse;

use crate::execute::{self, Ended};
use anyhow::{Context, Result};
use parse::Parser;
pub use parse::{Failure, Kind};
use serde::Serialize;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How many of the last lines of each stream we remember.
const TAIL: usize = 20;

/// How much of a line we look at. All of it goes to the log.
const LINE: usize = 1 << 20;

/// What a command said, in short.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Digest {
    /// What it ended with. Nothing if a signal ended it.
    pub exit_code: Option<i32>,
    /// The signal that ended it.
    pub signal: Option<i32>,
    /// How long it took.
    pub wall_ms: f64,
    /// The errors and the tests that failed, in their order, 1,000 at most.
    pub failures: Vec<Failure>,
    /// How many there were.
    pub failures_total: u64,
    /// How many warnings, each one once.
    pub warnings: u64,
    /// The tests that passed, if somebody counted them.
    pub tests_passed: Option<u64>,
    /// The tests that failed, if somebody counted them.
    pub tests_failed: Option<u64>,
    /// The end of what it said, if it ended badly and there is no error that we understand: first the end of its
    /// standard output and then that of its standard error, where the reason is most of the time.
    pub tail: Vec<String>,
    /// Where all of it is.
    pub log: PathBuf,
    /// How many lines it has.
    pub log_lines: u64,
}

/// What both streams write to.
struct Sink {
    log: File,
    /// The messages of Cargo as they came. In the log they are as people read them.
    raw: Option<File>,
    lines: u64,
    parser: Parser,
    tails: [VecDeque<String>; 2],
    problem: Option<std::io::Error>,
}

/// Runs a command, keeps all that it says in `log`, and says what matters.
pub fn run(command: &mut Command, log: &Path) -> Result<(Digest, Ended)> {
    if let Some(folder) = log.parent() {
        std::fs::create_dir_all(folder).with_context(|| format!("{}", folder.display()))?;
    }
    let file = private_file(log).with_context(|| format!("{}", log.display()))?;
    let sink = Arc::new(Mutex::new(Sink {
        log: file,
        raw: None,
        lines: 0,
        parser: Parser::default(),
        tails: Default::default(),
        problem: None,
    }));
    // This one is only made if there are any.
    let messages = log.with_extension("messages.jsonl");
    let (over, done) = channel();
    let program = command.get_program().to_string_lossy().into_owned();
    let began = Instant::now();
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let ended = execute::run(command, |child| {
        if let Some(stdout) = child.stdout.take() {
            read(stdout, 0, &sink, &messages, over.clone());
        }
        if let Some(stderr) = child.stderr.take() {
            read(stderr, 1, &sink, &messages, over);
        }
    })
    .with_context(|| program)?;
    let wall = began.elapsed();
    drain(&done);
    let mut sink = sink.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(problem) = sink.problem.take() {
        return Err(problem).with_context(|| format!("the log is not whole: {}", log.display()));
    }
    let found = std::mem::take(&mut sink.parser).finish();
    let tail = if !ended.ok() && found.failures.is_empty() {
        sink.tails.iter_mut().flat_map(|tail| tail.drain(..)).collect()
    } else {
        Vec::new()
    };
    let digest = Digest {
        exit_code: ended.code,
        signal: ended.signal,
        wall_ms: wall.as_secs_f64() * 1e3,
        failures: found.failures,
        failures_total: found.failures_total,
        warnings: found.warnings,
        tests_passed: found.tests_passed,
        tests_failed: found.tests_failed,
        tail,
        log: log.to_owned(),
        log_lines: sink.lines,
    };
    Ok((digest, ended))
}

/// A new file only for its owner, that nobody takes away while we write to it.
fn private_file(path: &Path) -> std::io::Result<File> {
    lab_core::private::private_file(path).inspect(|file| lab_core::kept::hold(file))
}

/// Waits until both have been read. Something that the command left running can still have them open, as the server of
/// a cache does, and then we wait only until it has been quiet for two seconds.
fn drain(done: &Receiver<bool>) {
    let mut open = 2;
    while open > 0 {
        match done.recv_timeout(Duration::from_secs(2)) {
            Ok(true) => open -= 1,
            Ok(false) => {}
            Err(_) => return,
        }
    }
}

/// Reads one stream in a thread, the standard output (0) or the standard error (1). It says `false` for each piece, and `true` at the end.
fn read(from: impl Read + Send + 'static, which: usize, sink: &Arc<Mutex<Sink>>, messages: &Path, over: Sender<bool>) {
    let (sink, messages) = (Arc::clone(sink), messages.to_owned());
    std::thread::spawn(move || {
        let mut from = BufReader::with_capacity(1 << 16, from);
        let mut line = Vec::new();
        loop {
            line.clear();
            // A line without an end cannot take all the memory: it is cut in pieces.
            match (&mut from).take(LINE as u64 * 16).read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => sink.lock().unwrap_or_else(PoisonError::into_inner).take(&line, which, &messages),
            }
            let _ = over.send(false);
        }
        let _ = over.send(true);
    });
}

impl Sink {
    fn take(&mut self, line: &[u8], which: usize, messages: &Path) {
        if let Err(problem) = self.keep(line, which, messages) {
            self.problem.get_or_insert(problem);
        }
    }

    fn keep(&mut self, line: &[u8], which: usize, messages: &Path) -> std::io::Result<()> {
        let text = String::from_utf8_lossy(&line[..line.len().min(LINE)]);
        let text = text.trim_end_matches(['\n', '\r']);
        if let Some(rendered) = self.parser.cargo(text) {
            // The log is for people: what Cargo would have printed is there, and its messages are next to it.
            let raw = match &mut self.raw {
                Some(raw) => raw,
                None => self.raw.insert(private_file(messages)?),
            };
            raw.write_all(line)?;
            if !rendered.is_empty() {
                self.lines += rendered.lines().count() as u64;
                self.log.write_all(rendered.as_bytes())?;
            }
            return Ok(());
        }
        self.lines += 1;
        self.log.write_all(line)?;
        let plain = parse::plain(text);
        self.parser.line(&plain);
        if !plain.trim().is_empty() {
            let tail = &mut self.tails[which];
            if tail.len() == TAIL {
                tail.pop_front();
            }
            tail.push_back(plain.chars().take(400).collect());
        }
        Ok(())
    }
}

impl Digest {
    /// For people and for models, with `most` lines of failures at most.
    pub fn text(&self, most: usize) -> String {
        let mut out = String::new();
        let end = match (self.exit_code, self.signal) {
            (Some(0), _) => "ok".to_owned(),
            (Some(code), _) => format!("failed with {code}"),
            (None, Some(signal)) => format!("ended by signal {signal}"),
            (None, None) => "ended without saying how".to_owned(),
        };
        let _ = write!(out, "{end} in {:.1} s", self.wall_ms / 1e3);
        let count = |kind| self.failures.iter().filter(|one| one.kind == kind).count() as u64;
        // Those that did not fit in the list are told by the total.
        let errors = count(Kind::Error);
        for (number, name) in [
            (Some(errors).filter(|errors| *errors > 0), "errors"),
            (Some(self.warnings).filter(|warnings| *warnings > 0), "warnings"),
            (self.tests_failed.or(Some(count(Kind::Test)).filter(|tests| *tests > 0)), "tests failed"),
            (self.tests_passed, "tests passed"),
        ] {
            if let Some(number) = number {
                let _ = write!(out, ", {number} {name}");
            }
        }
        out.push('\n');
        let (mut lines, mut shown) = (0, 0);
        for one in &self.failures {
            let text = one.text();
            // The first one is always there, however long it is.
            if shown > 0 && lines + text.lines().count() > most {
                break;
            }
            lines += text.lines().count();
            shown += 1;
            out.push_str(&text);
        }
        if self.failures_total > shown {
            let _ = writeln!(out, "and {} more, in the log", self.failures_total - shown);
        }
        if self.exit_code == Some(0) && self.failures_total > 0 {
            out.push_str("It ended with 0 all the same.\n");
        }
        if !self.tail.is_empty() {
            let skip = self.tail.len().saturating_sub(most.max(5));
            out.push_str("Its last lines:\n");
            for line in &self.tail[skip..] {
                let _ = writeln!(out, "  {line}");
            }
        }
        let _ = writeln!(out, "log: {} ({} lines)", self.log.display(), self.log_lines);
        out
    }
}

/// Asks Cargo for its messages in JSON, if it is a command that has them and nobody has said something else. Only how it
/// speaks changes, and not what it does.
pub fn ask_for_json(command: &[String]) -> Vec<String> {
    let mut command = command.to_vec();
    let is_cargo = command.first().and_then(|one| Path::new(one).file_name()).is_some_and(|name| name == "cargo");
    let end = command.iter().position(|one| one == "--").unwrap_or(command.len());
    if !is_cargo || command[..end].iter().any(|one| one.starts_with("--message-format")) {
        return command;
    }
    // Before the name there can be a toolchain, `+nightly`, and options without a value.
    let name = command[1..end].iter().position(|one| !one.starts_with(['+', '-'])).map(|at| at + 1);
    if let Some(at) = name
        && matches!(command[at].as_str(), "build" | "b" | "check" | "c" | "clippy" | "test" | "t" | "bench" | "rustc")
    {
        command.insert(at + 1, "--message-format=json".to_owned());
    }
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        text.split(' ').map(str::to_owned).collect()
    }

    #[test]
    fn only_cargo_is_asked_and_only_when_nobody_has() {
        for (before, after) in [
            ("cargo check -p x", "cargo check --message-format=json -p x"),
            (
                "/bin/cargo +nightly -q t -- --nocapture",
                "/bin/cargo +nightly -q t --message-format=json -- --nocapture",
            ),
            ("cargo build --message-format=short", "cargo build --message-format=short"),
            ("cargo nextest run", "cargo nextest run"),
            ("cargo fmt -- build", "cargo fmt -- build"),
            ("make build", "make build"),
            ("cargo", "cargo"),
        ] {
            assert_eq!(ask_for_json(&words(before)), words(after), "{before}");
        }
    }

    fn sh(script: &str) -> (Digest, String) {
        let folder = tempfile::tempdir().unwrap();
        let log = folder.path().join("logs/x.log");
        let mut command = Command::new("sh");
        command.args(["-c", script]).stdin(Stdio::null());
        let (digest, _) = run(&mut command, &log).unwrap();
        (digest, std::fs::read_to_string(&log).unwrap())
    }

    // These are together because the signals that are passed on are of the whole program.
    #[test]
    fn what_is_said_and_what_is_kept() {
        let (digest, log) = sh("for i in $(seq 500); do echo line $i; done; echo sad >&2; exit 3");
        assert_eq!((digest.exit_code, digest.log_lines, digest.failures_total), (Some(3), 501, 0));
        assert_eq!(log.lines().count(), 501);
        let text = digest.text(10);
        // We do not understand why, so the end is there as it is.
        assert!(text.starts_with("failed with 3") && text.contains("line 500") && text.contains("sad"), "{text}");
        assert!(text.lines().count() < 15, "{text}");

        let (digest, _) = sh("echo 'src/a.c:3:7: error: no such thing'; exit 0");
        let text = digest.text(10);
        assert!(text.contains("src/a.c:3:7") && text.contains("ended with 0 all the same"), "{text}");

        let (digest, _) = sh("kill -KILL $$");
        assert_eq!((digest.exit_code, digest.signal), (None, Some(9)));
        assert!(digest.text(10).starts_with("ended by signal 9"));

        let (digest, log) = sh("echo fine");
        assert!(digest.text(10).starts_with("ok in "));
        assert_eq!((digest.tail.len(), log.as_str()), (0, "fine\n"));

        // Somebody who stays has the pipe, and we do not wait for them.
        let began = Instant::now();
        let (digest, _) = sh("sleep 30 & echo $!");
        assert_eq!(digest.log_lines, 1);
        assert!(began.elapsed() < Duration::from_secs(20));
    }
}
