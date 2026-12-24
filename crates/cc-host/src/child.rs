//! What one command costs.

use crate::guard::Group;
use lab_core::measure::{Measure, Unit};
use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};
use serde::Serialize;
use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How much we keep of what a command prints. What comes after it is read and thrown away.
const KEPT: usize = 64 << 20;

/// How a command ended, and what it cost.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Finished {
    /// From before it was started until it ended, by the monotonic clock.
    pub wall: Duration,
    /// Processor time of its own code, with the children that it waited for.
    pub user: Duration,
    /// Processor time of the system for it, with the children that it waited for.
    pub system: Duration,
    /// The most memory that it had, or that one of the children had for which it waited. They are not added up.
    pub max_rss_bytes: u64,
    /// What it ended with. Nothing if a signal ended it.
    pub exit_code: Option<i32>,
    /// The signal that ended it.
    pub signal: Option<i32>,
    /// Whether we ended it, because it took too long.
    pub timed_out: bool,
    /// Pages of memory that had to be brought, from the disk or not.
    pub page_faults: u64,
    /// What it printed, if the command had `Stdio::piped()` there.
    #[serde(skip)]
    pub stdout: Vec<u8>,
    /// What it printed for whoever watches, if the command had `Stdio::piped()` there.
    #[serde(skip)]
    pub stderr: Vec<u8>,
    /// What only a Mac counts.
    pub counters: Option<Counters>,
}

/// What a Mac counts about one process, without its children.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Counters {
    /// Energy, in millijoules.
    pub energy_mj: Option<f64>,
    /// Instructions.
    pub instructions: Option<u64>,
    /// Cycles of the processor.
    pub cycles: Option<u64>,
    /// How much of its processor time was on performance cores, from 0 to 1. Nothing if the system does not count it.
    pub performance_share: Option<f64>,
}

impl Finished {
    /// Whether it ended by itself, with 0.
    pub fn ok(&self) -> bool {
        self.exit_code == Some(0) && !self.timed_out
    }

    /// In a few words, why it is not [`ok`](Self::ok).
    pub fn problem(&self) -> Option<String> {
        match (self.timed_out, self.exit_code, self.signal) {
            (true, ..) => Some("timed out".to_owned()),
            (_, Some(0), _) => None,
            (_, Some(code), _) => Some(format!("ended with {code}")),
            (_, None, Some(signal)) => Some(format!("ended by signal {signal}")),
            (_, None, None) => Some("ended without saying how".to_owned()),
        }
    }

    /// Adds its numbers to a measure, with the names of `docs/metrics.md`. If it did not end well, it counts as a
    /// failure and its numbers stay out.
    pub fn record(&self, measure: &mut Measure) {
        if let Some(problem) = self.problem() {
            return measure.failed(problem);
        }
        measure.sample("wall_ms", Unit::Ms, ms(self.wall));
        measure.sample("user_ms", Unit::Ms, ms(self.user));
        measure.sample("system_ms", Unit::Ms, ms(self.system));
        measure.sample("max_rss_bytes", Unit::Bytes, self.max_rss_bytes as f64);
        if let Some(energy) = self.counters.and_then(|counters| counters.energy_mj) {
            measure.sample("energy_mj", Unit::Millijoules, energy);
        }
    }
}

/// A duration in milliseconds.
pub(crate) fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1e3
}

/// Runs a command once, waits for it, and says what it cost.
///
/// It gets a group of processes of its own. When it takes longer than `timeout`, all of the group is ended, and what
/// it leaves behind in the group when it ends is ended too. What it prints goes where the command says. If that is a
/// pipe, it is in the answer, 64 MiB of each at most. If nothing is said it goes where ours goes. A pipe to its standard
/// input is closed at once.
pub fn measure(command: Command, timeout: Option<Duration>) -> io::Result<Finished> {
    measure_with(command, timeout, |_| ())
}

/// The same as [`measure`], and tells somebody the number of the process as soon as it is there, for whoever wants to
/// look at it meanwhile. The command does not wait for `started`, but we do.
pub fn measure_with(
    mut command: Command,
    timeout: Option<Duration>,
    started: impl FnOnce(u32),
) -> io::Result<Finished> {
    command.process_group(0);
    #[cfg(target_os = "linux")]
    // SAFETY: between the fork and the program it makes one call to the system, and does not ask for memory. It is told
    // when the thread that starts it ends, and that is this one, which stays here until the command has ended.
    unsafe {
        command.pre_exec(|| match libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        });
    }
    let began = Instant::now();
    let mut child = command.spawn()?;
    let pid = child.id();
    let group = match Group::enter(pid) {
        Ok(group) => group,
        Err(problem) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(problem);
        }
    };
    drop(child.stdin.take());
    let stdout = child.stdout.take().map(Printed::read);
    let stderr = child.stderr.take().map(Printed::read);

    let late = AtomicBool::new(false);
    let ended = std::thread::scope(|scope| {
        let (over, wait) = channel::<()>();
        if let Some(timeout) = timeout {
            let (late, group) = (&late, &group);
            scope.spawn(move || {
                let left = timeout.saturating_sub(began.elapsed());
                if wait.recv_timeout(left) == Err(RecvTimeoutError::Timeout) {
                    late.store(true, Ordering::SeqCst);
                    // Nobody has waited for it yet: that is done after this thread has ended.
                    group.kill();
                }
            });
        }
        started(pid);
        let ended = wait_until_it_ends(pid);
        let wall = began.elapsed();
        drop(over);
        ended.map(|()| wall)
    });
    if ended.is_err() {
        let _ = child.kill();
    }
    // It has ended and nobody has waited for it, so its number and that of its group are still its own.
    let counters = counters(pid);
    group.kill();
    let (status, usage) = wait4(pid)?;
    drop(group);
    let status = std::process::ExitStatus::from_raw_status(status);
    Ok(Finished {
        wall: ended?,
        user: duration(usage.ru_utime),
        system: duration(usage.ru_stime),
        // A Mac says bytes, and Linux KiB.
        max_rss_bytes: positive(usage.ru_maxrss) * if cfg!(target_os = "macos") { 1 } else { 1024 },
        exit_code: status.0,
        signal: status.1,
        timed_out: late.into_inner() && status.1 == Some(libc::SIGKILL),
        page_faults: positive(usage.ru_minflt) + positive(usage.ru_majflt),
        stdout: stdout.map(Printed::finish).unwrap_or_default(),
        stderr: stderr.map(Printed::finish).unwrap_or_default(),
        counters,
    })
}

/// What a command answers on its standard output, if it ends well and in time. What it says otherwise is not shown.
#[allow(dead_code)]
pub(crate) fn answer(mut command: Command, timeout: Duration) -> Option<String> {
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let finished = measure(command, Some(timeout)).ok()?;
    finished.ok().then(|| String::from_utf8_lossy(&finished.stdout).into_owned())
}

/// A program that runs until this goes, and then ends with all that it started.
#[allow(dead_code)]
#[derive(Debug)]
pub(crate) struct Background {
    child: std::process::Child,
    group: Group,
}

impl Background {
    #[allow(dead_code)]
    pub(crate) fn start(mut command: Command) -> io::Result<Self> {
        let mut child = command.process_group(0).spawn()?;
        match Group::enter(child.id()) {
            Ok(group) => Ok(Self { child, group }),
            Err(problem) => {
                let _ = child.kill();
                let _ = child.wait();
                Err(problem)
            }
        }
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        // Nobody else waits for it, so its number is still its own.
        self.group.kill();
        let _ = self.child.wait();
    }
}

trait Raw {
    fn from_raw_status(status: i32) -> (Option<i32>, Option<i32>);
}

impl Raw for std::process::ExitStatus {
    /// The code and the signal.
    fn from_raw_status(status: i32) -> (Option<i32>, Option<i32>) {
        use std::os::unix::process::ExitStatusExt;
        let status = std::process::ExitStatus::from_raw(status);
        (status.code(), status.signal())
    }
}

/// Waits until it has ended, and leaves it there for whoever asks what it cost.
fn wait_until_it_ends(pid: u32) -> io::Result<()> {
    let pid = i32::try_from(pid).ok().and_then(Pid::from_raw).ok_or_else(|| io::Error::other("not a process"))?;
    loop {
        match waitid(WaitId::Pid(pid), WaitIdOptions::EXITED | WaitIdOptions::NOWAIT) {
            Err(rustix::io::Errno::INTR) | Ok(None) => {}
            Err(problem) => return Err(problem.into()),
            Ok(Some(_)) => return Ok(()),
        }
    }
}

fn wait4(pid: u32) -> io::Result<(i32, libc::rusage)> {
    let pid = libc::pid_t::try_from(pid).map_err(io::Error::other)?;
    let mut status = 0;
    // SAFETY: it is made of numbers, and all of them can be zero.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    loop {
        // SAFETY: both are ours to write. It is our child, and nobody else waits for it.
        if unsafe { libc::wait4(pid, &mut status, 0, &mut usage) } == pid {
            return Ok((status, usage));
        }
        let problem = io::Error::last_os_error();
        if problem.kind() != io::ErrorKind::Interrupted {
            return Err(problem);
        }
    }
}

fn positive(number: libc::c_long) -> u64 {
    u64::try_from(number).unwrap_or(0)
}

fn duration(time: libc::timeval) -> Duration {
    Duration::from_secs(u64::try_from(time.tv_sec).unwrap_or(0))
        + Duration::from_micros(u64::try_from(time.tv_usec).unwrap_or(0))
}

#[cfg(target_os = "macos")]
fn counters(pid: u32) -> Option<Counters> {
    let all = crate::sys::process::counters(pid)?;
    let some = |n: u64| (n > 0).then_some(n);
    Some(Counters {
        // A virtual machine does not count these, and says zero.
        energy_mj: some(all.energy_nj).map(|nanos| nanos as f64 / 1e6),
        instructions: some(all.instructions),
        cycles: some(all.cycles),
        performance_share: (all.cpu_ns > 0 && all.energy_nj > 0)
            .then(|| (all.performance_ns as f64 / all.cpu_ns as f64).min(1.0)),
    })
}

#[cfg(target_os = "linux")]
fn counters(_: u32) -> Option<Counters> {
    None
}

/// Somebody who reads what a command prints, so that it never waits for us.
struct Printed {
    kept: Arc<Mutex<Vec<u8>>>,
    done: Receiver<()>,
}

impl Printed {
    fn read(mut from: impl Read + Send + 'static) -> Self {
        let kept = Arc::new(Mutex::new(Vec::new()));
        let (over, done) = channel();
        let to = Arc::clone(&kept);
        std::thread::spawn(move || {
            let mut buffer = vec![0; 1 << 16];
            loop {
                match from.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(count) => {
                        let Ok(mut kept) = to.lock() else { break };
                        let room = KEPT.saturating_sub(kept.len()).min(count);
                        kept.extend_from_slice(&buffer[..room]);
                    }
                    Err(problem) if problem.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            let _ = over.send(());
        });
        Self { kept, done }
    }

    /// What there is when everybody who could write has ended. Somebody who left the group can still have the pipe, and
    /// we do not wait for them more than a moment.
    fn finish(self) -> Vec<u8> {
        let _ = self.done.recv_timeout(Duration::from_secs(2));
        self.kept.lock().map(|mut kept| std::mem::take(&mut *kept)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", script]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        command
    }

    #[test]
    fn how_it_ended_and_what_it_said() {
        let finished = measure(sh("echo out; echo err >&2; exit 3"), None).unwrap();
        assert_eq!((finished.exit_code, finished.signal, finished.timed_out), (Some(3), None, false));
        assert_eq!((finished.stdout.as_slice(), finished.stderr.as_slice()), (&b"out\n"[..], &b"err\n"[..]));
        assert_eq!(finished.problem().as_deref(), Some("ended with 3"));
        let finished = measure(sh("kill -TERM $$"), None).unwrap();
        assert_eq!((finished.exit_code, finished.signal), (None, Some(libc::SIGTERM)));
        assert!(measure(Command::new("/no/such/program"), None).is_err());
    }

    #[test]
    fn processor_time_is_not_the_time_of_the_clock() {
        let finished = measure(sh("sleep 0.3"), None).unwrap();
        assert!(finished.wall >= Duration::from_millis(300) && finished.user + finished.system < finished.wall / 2);
        let work = "i=0; while [ $i -lt 200000 ]; do i=$((i+1)); done";
        let finished = measure(sh(work), None).unwrap();
        assert!(finished.user > Duration::from_millis(10), "{finished:?}");
        assert!(finished.user + finished.system <= finished.wall + Duration::from_millis(50), "{finished:?}");
        // A shell has between one and a hundred megabytes, in bytes and not in KiB.
        assert!((500_000..100_000_000).contains(&finished.max_rss_bytes), "{finished:?}");
    }

    #[test]
    fn what_takes_too_long_goes_with_all_that_it_started() {
        let folder = tempfile::tempdir().unwrap();
        let pid = folder.path().join("pid");
        let script = format!("sleep 60 & echo $! > '{}'; wait", pid.display());
        let began = Instant::now();
        let finished = measure(sh(&script), Some(Duration::from_millis(700))).unwrap();
        assert!(finished.timed_out && !finished.ok(), "{finished:?}");
        assert!(began.elapsed() < Duration::from_secs(30));
        let pid: u32 = std::fs::read_to_string(pid).unwrap().trim().parse().unwrap();
        gone(pid);
    }

    #[test]
    fn what_it_leaves_behind_goes_too() {
        let finished = measure(sh("sleep 60 > /dev/null 2>&1 & echo $!"), None).unwrap();
        assert!(finished.ok(), "{finished:?}");
        gone(String::from_utf8(finished.stdout).unwrap().trim().parse().unwrap());
    }

    /// Waits until there is no such process.
    fn gone(pid: u32) {
        let limit = Instant::now() + Duration::from_secs(20);
        let there = || crate::sys::processes().iter().any(|one| one.pid == pid && !one.ended && one.name == "sleep");
        while there() {
            assert!(Instant::now() < limit, "{pid} is still there");
            std::thread::yield_now();
        }
    }

    #[test]
    fn more_than_a_pipe_can_hold() {
        let finished = measure(sh("head -c 3000000 /dev/zero"), None).unwrap();
        assert_eq!(finished.stdout.len(), 3_000_000);
    }

    #[test]
    fn a_failure_is_not_a_time() {
        let mut measured = Measure::new("x");
        measure(sh("exit 0"), None).unwrap().record(&mut measured);
        measure(sh("exit 1"), None).unwrap().record(&mut measured);
        assert_eq!(measured.metrics["wall_ms"].samples.len(), 1);
        assert_eq!(measured.failures["ended with 1"], 1);
    }
}
