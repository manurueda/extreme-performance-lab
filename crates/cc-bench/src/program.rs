//! One program with a limit of time, that leaves nobody behind.

use crate::stop::Stop;
use anyhow::{Context, Result, bail};
use lab_core::clock::{Clock, Stamp, SystemClock};
use rustix::io::Errno;
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};
use serde::Serialize;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

/// How often whoever waits for a program looks at its limits. The end of the program itself is seen at once.
const LOOK: Duration = Duration::from_millis(50);

/// The most that a program may write. Whoever writes more is in a loop.
pub const MOST_OUTPUT: u64 = 256 << 20;

/// How a program ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// By itself, with this code.
    Exited(i32),
    /// Somebody else ended it with this signal.
    Signalled(i32),
    /// We ended it: its time was over.
    TimedOut,
    /// We ended it: it wrote without end.
    TooMuchOutput,
    /// We ended it: somebody told us to stop.
    Stopped,
}

impl How {
    /// Whether it ended by itself and well.
    pub fn ok(&self) -> bool {
        *self == Self::Exited(0)
    }

    /// The code, if it ended by itself.
    pub fn code(&self) -> Option<i32> {
        match self {
            Self::Exited(code) => Some(*code),
            _ => None,
        }
    }
}

impl std::fmt::Display for How {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Exited(code) => write!(f, "ended with {code}"),
            Self::Signalled(signal) => write!(f, "was ended by signal {signal}"),
            Self::TimedOut => f.write_str("did not end in its time"),
            Self::TooMuchOutput => write!(f, "wrote more than {} MiB", MOST_OUTPUT >> 20),
            Self::Stopped => f.write_str("was stopped"),
        }
    }
}

/// A program that has ended, and when.
#[derive(Debug, Clone)]
pub struct Ended {
    /// How.
    pub how: How,
    /// Just before it was started.
    pub began: Stamp,
    /// When it ended.
    pub ended: Stamp,
}

impl Ended {
    /// How long it took.
    pub fn took(&self) -> Duration {
        self.ended.since(self.began)
    }
}

/// Runs a program until it ends, its time is over or somebody says stop. It gets nothing to read, and what it writes
/// goes to these files, that can be the same one.
///
/// It has a group of processes of its own, and whoever is left in it at the end is ended too.
pub fn run(mut command: Command, out: File, err: File, limit: Duration, stop: &Stop) -> std::io::Result<Ended> {
    let watched = [out.try_clone()?, err.try_clone()?];
    command.stdin(Stdio::null()).stdout(out).stderr(err).process_group(0);
    #[cfg(target_os = "linux")]
    // SAFETY: between the fork and the program it makes one call to the system, and does not ask for memory. The kernel
    // sends the signal when the thread that started it ends, and this one stays here until the program has ended.
    unsafe {
        command.pre_exec(|| match libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) {
            0 => Ok(()),
            _ => Err(std::io::Error::last_os_error()),
        });
    }
    let (clock, began, timer) = (SystemClock, SystemClock.now(), Instant::now());
    let mut child = command.spawn()?;
    let pid = Pid::from_child(&child);
    let (mut ours, mut ended) = (None, None);
    std::thread::scope(|scope| {
        let (say, hear) = channel();
        scope.spawn(move || {
            wait_until_it_ends(pid);
            let _ = say.send(clock.now());
        });
        loop {
            let left = limit.saturating_sub(timer.elapsed());
            match hear.recv_timeout(left.min(LOOK).max(Duration::from_millis(1))) {
                Ok(at) => return ended = Some(at),
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {}
            }
            if ours.is_some() {
                continue;
            }
            let size = || watched.iter().filter_map(|file| Some(file.metadata().ok()?.len())).max().unwrap_or(0);
            ours = if stop.asked() {
                Some(How::Stopped)
            } else if timer.elapsed() >= limit {
                Some(How::TimedOut)
            } else if size() > MOST_OUTPUT {
                Some(How::TooMuchOutput)
            } else {
                None
            };
            if ours.is_some() {
                // Nobody has waited for it yet, so the number of the group is still its own.
                let _ = kill_process_group(pid, Signal::KILL);
            }
        }
    });
    // It has ended and nobody has waited for it: until then nobody else can have its number.
    let _ = kill_process_group(pid, Signal::KILL);
    let status = child.wait()?;
    // Who ended by itself while we were about to end it did so in time.
    let how = match (status.code(), ours) {
        (Some(code), _) => How::Exited(code),
        (None, Some(ours)) => ours,
        (None, None) => How::Signalled(status.signal().unwrap_or(0)),
    };
    Ok(Ended { how, began, ended: ended.unwrap_or_else(|| SystemClock.now()) })
}

/// Waits until it has ended, and leaves it there for whoever has to take it away.
pub(crate) fn wait_until_it_ends(pid: Pid) {
    while let Err(Errno::INTR) | Ok(None) = waitid(WaitId::Pid(pid), WaitIdOptions::EXITED | WaitIdOptions::NOWAIT) {}
}

/// What a program answers on its standard output, without the last line break. If it does not end well, the error says
/// how, and the end of what it wrote for whoever watches.
pub fn answer(command: Command, limit: Duration, stop: &Stop) -> Result<String> {
    let name = command.get_program().to_string_lossy().into_owned();
    let first = command.get_args().find(|word| !word.to_string_lossy().starts_with('-')).unwrap_or_default();
    let what = format!("{name} {}", first.to_string_lossy()).trim_end().to_owned();
    let (out, err) = (tempfile::tempfile()?, tempfile::tempfile()?);
    let ended = run(command, out.try_clone()?, err.try_clone()?, limit, stop)
        .with_context(|| format!("`{name}` cannot be started"))?;
    if !ended.how.ok() {
        bail!("`{what}` {}: {}", ended.how, tail(err, 2_000).trim());
    }
    let mut text = Vec::new();
    let mut out = out;
    out.seek(SeekFrom::Start(0))?;
    out.read_to_end(&mut text)?;
    Ok(String::from_utf8_lossy(&text).trim_end_matches('\n').to_owned())
}

/// The end of a file, as text: so many bytes at most, from the beginning of a line if there is one.
pub fn tail_of(path: &Path, bytes: u64) -> String {
    File::open(path).map(|file| tail(file, bytes)).unwrap_or_default()
}

fn tail(mut file: File, bytes: u64) -> String {
    let size = file.metadata().map(|all| all.len()).unwrap_or(0);
    let skipped = size.saturating_sub(bytes);
    let mut text = Vec::new();
    let _ = file.seek(SeekFrom::Start(skipped)).and_then(|_| file.take(bytes).read_to_end(&mut text));
    let text = String::from_utf8_lossy(&text).into_owned();
    match text.split_once('\n') {
        Some((_, rest)) if skipped > 0 && !rest.is_empty() => rest.to_owned(),
        _ => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        command
    }

    fn how(script: &str, limit: Duration, stop: &Stop) -> How {
        run(shell(script), tempfile::tempfile().unwrap(), tempfile::tempfile().unwrap(), limit, stop).unwrap().how
    }

    #[test]
    fn it_says_how_it_ended() {
        let long = Duration::from_secs(60);
        let stop = Stop::default();
        assert_eq!(how("exit 3", long, &stop), How::Exited(3));
        assert_eq!(how("kill -9 $$", long, &stop), How::Signalled(9));
        assert_eq!(how("sleep 60", Duration::from_millis(100), &stop), How::TimedOut);
        stop.ask();
        assert_eq!(how("sleep 60", long, &stop), How::Stopped);
    }

    #[test]
    fn whoever_it_leaves_behind_is_ended() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("pid");
        let script = format!("sleep 600 & echo $! > '{}'", file.display());
        assert!(how(&script, Duration::from_secs(60), &Stop::default()).ok());
        let pid: i32 = std::fs::read_to_string(file).unwrap().trim().parse().unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        // It is somebody else who takes it away once it has ended, and that takes a moment.
        while rustix::process::test_kill_process(Pid::from_raw(pid).unwrap()).is_ok() {
            assert!(Instant::now() < until, "it is still there");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn an_answer_or_why_there_is_none() {
        let ask = |script| answer(shell(script), Duration::from_secs(60), &Stop::default());
        assert_eq!(ask("echo one; echo two; echo no >&2").unwrap(), "one\ntwo");
        let problem = ask("echo because >&2; exit 4").unwrap_err().to_string();
        assert!(problem.contains("ended with 4") && problem.contains("because"), "{problem}");
        assert!(answer(Command::new("no-such-program"), LOOK, &Stop::default()).is_err());
    }

    #[test]
    fn the_end_of_a_file_begins_with_a_line() {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), "first\nsecond\nthird\n").unwrap();
        assert_eq!(tail_of(file.path(), 100), "first\nsecond\nthird\n");
        assert_eq!(tail_of(file.path(), 9), "third\n");
        assert_eq!(tail_of(Path::new("/no/such/file"), 9), "");
    }
}
