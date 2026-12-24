//! Runs a command as if we were not there: with our terminal, our signals and its own end.

use std::io;
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, Command, ExitCode, ExitStatus};
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};

/// The command that gets the signals that we get.
static CHILD: AtomicI32 = AtomicI32::new(0);
/// Those that came before there was a command, one bit for each.
static EARLY: AtomicU32 = AtomicU32::new(0);

const PASSED: [libc::c_int; 6] =
    [libc::SIGINT, libc::SIGTERM, libc::SIGHUP, libc::SIGQUIT, libc::SIGUSR1, libc::SIGUSR2];

/// How it ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ended {
    /// With what. Nothing if a signal ended it.
    pub code: Option<i32>,
    /// The signal that ended it.
    pub signal: Option<i32>,
}

impl From<ExitStatus> for Ended {
    fn from(status: ExitStatus) -> Self {
        Self { code: status.code(), signal: status.signal() }
    }
}

impl Ended {
    /// Whether it ended with 0.
    pub fn ok(self) -> bool {
        self.code == Some(0)
    }

    /// Ends this program in the same way. If a signal ended the command, the same one ends us, so that whoever waits for
    /// us sees what they would have seen.
    pub fn follow(self) -> ExitCode {
        if let Some(signal) = self.signal {
            let none = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
            // SAFETY: the first only reads `none`, and the others take numbers. We leave no file with our memory: the
            // command has left its own.
            unsafe {
                libc::setrlimit(libc::RLIMIT_CORE, &none);
                libc::signal(signal, libc::SIG_DFL);
                libc::raise(signal);
            }
            // Only if that signal does not end anybody.
            return ExitCode::from(u8::try_from(128 + signal).unwrap_or(255));
        }
        ExitCode::from(self.code.and_then(|code| u8::try_from(code).ok()).unwrap_or(255))
    }
}

/// Runs it until it ends. It stays in our group of processes, so a terminal talks to both, and what somebody sends only
/// to us is passed on. `started` gets it as soon as it runs.
pub fn run(command: &mut Command, started: impl FnOnce(&mut Child)) -> io::Result<Ended> {
    EARLY.store(0, Ordering::SeqCst);
    let _pass = Pass::begin()?;
    let mut child = command.spawn()?;
    CHILD.store(i32::try_from(child.id()).unwrap_or(0), Ordering::SeqCst);
    let early = EARLY.swap(0, Ordering::SeqCst);
    for signal in PASSED.into_iter().filter(|signal| early & (1 << signal) != 0) {
        send(CHILD.load(Ordering::SeqCst), signal);
    }
    started(&mut child);
    // First until it has ended and then for good: in between, no signal can go to somebody else with its number.
    let pid = i32::try_from(child.id()).ok().and_then(rustix::process::Pid::from_raw);
    if let Some(pid) = pid {
        use rustix::process::{WaitId, WaitIdOptions, waitid};
        let ended = || waitid(WaitId::Pid(pid), WaitIdOptions::EXITED | WaitIdOptions::NOWAIT);
        while matches!(ended(), Err(rustix::io::Errno::INTR)) {}
    }
    CHILD.store(0, Ordering::SeqCst);
    child.wait().map(Ended::from)
}

fn send(pid: i32, signal: libc::c_int) {
    if pid > 0 {
        // SAFETY: it takes two numbers. It is our child, and nobody has waited for it.
        unsafe { libc::kill(pid, signal) };
    }
}

/// Our signals go to the command until this goes.
struct Pass(Vec<(libc::c_int, libc::sigaction)>);

impl Pass {
    fn begin() -> io::Result<Self> {
        let mut before = Self(Vec::with_capacity(PASSED.len()));
        for signal in PASSED {
            // SAFETY: both are made of numbers and sets of signals, and all of it can be zero.
            let (mut action, mut old): (libc::sigaction, libc::sigaction) = unsafe { std::mem::zeroed() };
            action.sa_sigaction =
                pass as extern "C" fn(libc::c_int, *mut libc::siginfo_t, *mut libc::c_void) as libc::sighandler_t;
            action.sa_flags = libc::SA_SIGINFO | libc::SA_RESTART;
            // SAFETY: it only writes `old`.
            unsafe { libc::sigaction(signal, std::ptr::null(), &mut old) };
            if old.sa_sigaction == libc::SIG_IGN {
                // As under `nohup`: the command ignores it too.
                continue;
            }
            // SAFETY: `pass` takes what a handler with `SA_SIGINFO` gets, and only calls what may be called from one.
            if unsafe { libc::sigaction(signal, &action, std::ptr::null_mut()) } != 0 {
                return Err(io::Error::last_os_error());
            }
            before.0.push((signal, old));
        }
        Ok(before)
    }
}

impl Drop for Pass {
    fn drop(&mut self) {
        for (signal, old) in &self.0 {
            // SAFETY: it is what the system said that there was before.
            unsafe { libc::sigaction(*signal, old, std::ptr::null_mut()) };
        }
    }
}

/// What a terminal sends goes to its whole group, so the command has it already. What somebody sends has their number.
extern "C" fn pass(signal: libc::c_int, info: *mut libc::siginfo_t, _: *mut libc::c_void) {
    // SAFETY: the system gives a handler with `SA_SIGINFO` a good `info`.
    let sender = if info.is_null() { 1 } else { unsafe { (*info).si_pid() } };
    if sender == 0 {
        return;
    }
    let child = CHILD.load(Ordering::SeqCst);
    if child > 0 {
        // SAFETY: it takes two numbers, and may be called here. While the number is there nobody has waited for it.
        unsafe { libc::kill(child, signal) };
    } else {
        EARLY.fetch_or(1 << signal, Ordering::SeqCst);
    }
}
