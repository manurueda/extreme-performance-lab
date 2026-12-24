//! A program inside of a terminal that is ours.
//!
//! The program gets a pseudo-terminal of the size that we say and is the leader of a session of its own, so it behaves
//! as in the window of a person: it draws, it asks the terminal things, and Ctrl-C reaches whatever is in front. We have
//! the other end. What it writes has to be read, because a terminal holds only a few kilobytes and whoever writes more
//! waits.
//!
//! ```no_run
//! use cc_term::{Size, pty::Session};
//! use std::process::Command;
//!
//! let mut session = Session::start(Command::new("sh").args(["-c", "stty size"]), Size::USUAL)?;
//! let mut screen = Vec::new();
//! let mut piece = [0; 4096];
//! loop {
//!     match session.read(&mut piece)? {
//!         0 => break,
//!         count => screen.extend_from_slice(&piece[..count]),
//!     }
//! }
//! assert_eq!(screen, b"40 120\r\n");
//! assert!(session.wait()?.success());
//! # Ok::<(), std::io::Error>(())
//! ```
//!
//! A session ends with its leader: whatever the leader left running in it is killed when somebody waits for it, kills it
//! or lets go of the [`Session`]. If we die without any of that, the system hangs up the terminal, and they get `SIGHUP`.

use crate::{Size, processes};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::{Mode, OFlags, fcntl_getfl, fcntl_setfl};
use rustix::io::{Errno, FdFlags, fcntl_setfd};
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::termios::tcsetwinsize;
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long [`Session::write_all`] waits for a program that does not read.
const PATIENCE: Duration = Duration::from_secs(10);

/// On a Mac a new terminal is inherited by whatever starts between two calls, and a terminal that somebody else has
/// open never ends. So nobody here starts anything in between.
static STARTING: Mutex<()> = Mutex::new(());

/// Opens a pseudo-terminal of this size: our end, and the one of the program.
pub fn open(size: Size) -> io::Result<(OwnedFd, OwnedFd)> {
    let _alone = STARTING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    open_alone(size)
}

fn open_alone(size: Size) -> io::Result<(OwnedFd, OwnedFd)> {
    let ours = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY)?;
    fcntl_setfd(&ours, FdFlags::CLOEXEC)?;
    grantpt(&ours)?;
    unlockpt(&ours)?;
    let name = ptsname(&ours, Vec::new())?;
    let theirs = rustix::fs::open(name, OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC, Mode::empty())?;
    // On a Mac our end has no size until somebody has opened the other one.
    tcsetwinsize(&theirs, size.winsize())?;
    // We never wait inside of a read or a write, so that nobody can hold us there.
    fcntl_setfl(&ours, fcntl_getfl(&ours)? | OFlags::NONBLOCK)?;
    Ok((ours, theirs))
}

/// A program inside of a terminal that is ours.
#[derive(Debug)]
pub struct Session {
    terminal: OwnedFd,
    child: Child,
    size: Size,
    status: Option<ExitStatus>,
}

impl Session {
    /// Starts a program in a new terminal. What `command` says about standard input, output and error is replaced.
    pub fn start(command: &mut Command, size: Size) -> io::Result<Self> {
        let _alone = STARTING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let (terminal, theirs) = open_alone(size)?;
        command.stdin(theirs.try_clone()?).stdout(theirs.try_clone()?).stderr(theirs);
        // SAFETY: between fork and exec only `setsid` and one `ioctl` are called. Both are only system calls, and nothing
        // is allocated or locked. Standard input is already the terminal by then.
        unsafe {
            command.pre_exec(|| {
                rustix::process::setsid()?;
                rustix::process::ioctl_tiocsctty(rustix::stdio::stdin())?;
                Ok(())
            });
        }
        let child = command.spawn();
        // The command still has their end open. While it has, the terminal never ends.
        command.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null());
        command.stderr(std::process::Stdio::null());
        Ok(Self { terminal, child: child?, size, status: None })
    }

    /// The number of the program. It is also the one of its group and of its session.
    pub fn pid(&self) -> Pid {
        Pid::from_child(&self.child)
    }

    /// How large the terminal is.
    pub fn size(&self) -> Size {
        self.size
    }

    /// Makes the terminal larger or smaller. The program that is in front gets `SIGWINCH`.
    pub fn resize(&mut self, size: Size) -> io::Result<()> {
        tcsetwinsize(&self.terminal, size.winsize())?;
        self.size = size;
        Ok(())
    }

    /// Waits until the program writes something, and gives what there is. Zero: it is over, and nobody has the terminal
    /// open any more.
    pub fn read(&self, buffer: &mut [u8]) -> io::Result<usize> {
        loop {
            if let Some(count) = self.read_within(buffer, Duration::from_secs(3600))? {
                return Ok(count);
            }
        }
    }

    /// The same, but not for longer than this. Nothing: it did not write in all that time.
    pub fn read_within(&self, buffer: &mut [u8], limit: Duration) -> io::Result<Option<usize>> {
        let end = Instant::now() + limit;
        loop {
            match rustix::io::read(&self.terminal, &mut *buffer) {
                Ok(count) => return Ok(Some(count)),
                // This is how Linux says that nobody has the terminal open.
                Err(Errno::IO) => return Ok(Some(0)),
                Err(Errno::INTR) => continue,
                Err(Errno::AGAIN) => {}
                Err(problem) => return Err(problem.into()),
            }
            if !wait_for(&self.terminal, PollFlags::IN, end)? {
                return Ok(None);
            }
        }
    }

    /// Types this, all of it. It fails after 10 seconds if the program does not read.
    pub fn write_all(&self, mut bytes: &[u8]) -> io::Result<()> {
        let mut end = Instant::now() + PATIENCE;
        while !bytes.is_empty() {
            match self.write_some(bytes)? {
                0 if !wait_for(&self.terminal, PollFlags::OUT, end)? => {
                    return Err(io::Error::new(io::ErrorKind::TimedOut, "the program does not read what is typed"));
                }
                0 => {}
                count => {
                    bytes = &bytes[count..];
                    end = Instant::now() + PATIENCE;
                }
            }
        }
        Ok(())
    }

    /// Types as much of this as there is room for, without waiting, and says how much it was.
    pub fn write_some(&self, bytes: &[u8]) -> io::Result<usize> {
        loop {
            match rustix::io::write(&self.terminal, bytes) {
                Ok(count) => return Ok(count),
                Err(Errno::INTR) => {}
                Err(Errno::AGAIN) => return Ok(0),
                Err(problem) => return Err(problem.into()),
            }
        }
    }

    /// Sends a signal to the program and to its group, as the terminal does with Ctrl-C.
    pub fn signal(&self, signal: Signal) -> io::Result<()> {
        if self.status.is_some() {
            return Ok(());
        }
        Ok(kill_process_group(self.pid(), signal)?)
    }

    /// How the program ended, if it has. Whatever it left running in its session is killed.
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        if self.status.is_none() && self.is_over()? {
            // Before we take the leader away: until then nobody else can have its number.
            processes::kill_session(self.pid());
            self.status = Some(self.child.wait()?);
        }
        Ok(self.status)
    }

    /// Waits until the program ends, and says how. What it writes from here on is thrown away, so read first.
    pub fn wait(&mut self) -> io::Result<ExitStatus> {
        loop {
            if let Some(status) = self.wait_within(Duration::from_secs(3600))? {
                return Ok(status);
            }
        }
    }

    /// The same, but not for longer than this.
    pub fn wait_within(&mut self, limit: Duration) -> io::Result<Option<ExitStatus>> {
        let end = Instant::now() + limit;
        let mut waste = [0; 4096];
        loop {
            if let Some(status) = self.try_wait()? {
                return Ok(Some(status));
            }
            if Instant::now() >= end {
                return Ok(None);
            }
            // On a Mac a program does not finish ending while there is something that it wrote and nobody read.
            let step = Duration::from_millis(2).min(end.saturating_duration_since(Instant::now()));
            if let Ok(Some(0)) | Err(_) = self.read_within(&mut waste, step) {
                std::thread::sleep(step);
            }
        }
    }

    /// Kills the program and everything in its session, and waits for it.
    pub fn kill(&mut self) -> io::Result<ExitStatus> {
        if self.status.is_none() {
            processes::kill_session(self.pid());
        }
        self.wait()
    }

    /// Whether the leader has ended. It is not taken away yet.
    fn is_over(&self) -> io::Result<bool> {
        let how = WaitIdOptions::EXITED | WaitIdOptions::NOWAIT | WaitIdOptions::NOHANG;
        loop {
            match waitid(WaitId::Pid(self.pid()), how) {
                Ok(status) => return Ok(status.is_some()),
                Err(Errno::INTR) => {}
                Err(problem) => return Err(problem.into()),
            }
        }
    }
}

impl AsFd for Session {
    /// Our end of the terminal, to wait for it together with others. It does not block.
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.terminal.as_fd()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.kill();
    }
}

/// Waits until something can be read or written, or this moment. An answer can come early, so whoever asks tries.
pub(crate) fn wait_for(what: &impl AsFd, how: PollFlags, end: Instant) -> io::Result<bool> {
    loop {
        let left = end.saturating_duration_since(Instant::now());
        let mut one = [PollFd::new(what, how)];
        match poll(&mut one, Some(&timespec(left))) {
            Ok(0) if left.is_zero() || Instant::now() >= end => return Ok(false),
            Ok(0) | Err(Errno::INTR) => {}
            Ok(_) => return Ok(true),
            Err(problem) => return Err(problem.into()),
        }
    }
}

/// A time as `poll` wants it. A day is as good as for ever, and all systems take it.
pub(crate) fn timespec(time: Duration) -> Timespec {
    let time = time.min(Duration::from_secs(86_400));
    // On Linux and on a Mac both are whole numbers of 64 bits.
    Timespec { tv_sec: time.as_secs() as i64, tv_nsec: i64::from(time.subsec_nanos()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Duration = Duration::from_secs(20);

    fn shell(script: &str) -> Session {
        Session::start(Command::new("sh").args(["-c", script]), Size::USUAL).unwrap()
    }

    fn all_of(session: &Session) -> String {
        let (mut all, mut piece) = (Vec::new(), [0; 4096]);
        loop {
            match session.read_within(&mut piece, LONG).unwrap().expect("it goes on writing") {
                0 => return String::from_utf8(all).unwrap(),
                count => all.extend_from_slice(&piece[..count]),
            }
        }
    }

    fn until(session: &Session, text: &str) -> String {
        let (mut all, mut piece) = (String::new(), [0; 4096]);
        while !all.contains(text) {
            let count =
                session.read_within(&mut piece, LONG).unwrap().unwrap_or_else(|| panic!("no {text:?}: {all:?}"));
            assert!(count > 0, "it ended without {text:?}: {all:?}");
            all.push_str(&String::from_utf8_lossy(&piece[..count]));
        }
        all
    }

    fn is_alive(pid: Pid) -> bool {
        rustix::process::test_kill_process(pid).is_ok()
    }

    #[test]
    fn a_program_is_in_a_terminal_of_the_size_that_we_say_and_leads_its_session() {
        let mut session = shell("tty >/dev/null && stty size && ps -o pid=,pgid=,sess= -p $$ && echo $$ && exit 7");
        let text = all_of(&session);
        let mut lines = text.lines();
        assert_eq!(lines.next(), Some("40 120"));
        let numbers: Vec<&str> = lines.next().unwrap().split_whitespace().collect();
        assert_eq!(numbers[0], numbers[1], "{text}");
        assert_eq!(session.wait().unwrap().code(), Some(7));
        assert_eq!(session.wait().unwrap().code(), Some(7), "asking again is not a mistake");
    }

    #[test]
    fn what_we_type_arrives_and_ctrl_c_is_a_signal() {
        let mut session =
            shell("trap 'echo caught; exit 3' INT; read line; echo \"got $line\"; while :; do sleep 1; done");
        session.write_all(b"hello\r").unwrap();
        until(&session, "got hello");
        session.write_all(b"\x03").unwrap();
        until(&session, "caught");
        assert_eq!(session.wait_within(LONG).unwrap().unwrap().code(), Some(3));
    }

    #[test]
    fn a_new_size_reaches_the_program() {
        let mut session = shell("trap 'stty size; exit 0' WINCH; echo ready; while :; do sleep 0.05; done");
        until(&session, "ready");
        session.resize(Size::new(77, 21)).unwrap();
        assert_eq!(session.size(), Size::new(77, 21));
        until(&session, "21 77");
    }

    #[test]
    fn everything_that_it_writes_arrives_in_order() {
        let mut session = shell("i=0; while [ $i -lt 20000 ]; do echo line $i; i=$((i+1)); done");
        let expected: String = (0..20000).map(|n| format!("line {n}\r\n")).collect();
        assert!(all_of(&session) == expected);
        assert!(session.wait().unwrap().success());
    }

    #[test]
    fn killing_takes_everybody_even_who_ignores_signals_or_has_a_group_of_its_own() {
        // `set -m` gives each one in the background a group of its own, as an interactive shell does.
        let mut session = shell(
            "trap '' HUP INT TERM; set -m; sleep 1000 & echo pid $!; (trap '' HUP; sleep 1000) & echo pid $!; echo ready; wait",
        );
        let text = until(&session, "ready");
        let pids: Vec<Pid> = text
            .lines()
            .filter_map(|line| line.strip_prefix("pid ")?.trim().parse().ok().and_then(Pid::from_raw))
            .collect();
        assert_eq!(pids.len(), 2, "{text}");
        assert!(pids.iter().all(|pid| is_alive(*pid)));
        session.kill().unwrap();
        // They are not our children, so the system takes them away, soon but not at once.
        let end = Instant::now() + LONG;
        while pids.iter().any(|pid| is_alive(*pid)) {
            assert!(Instant::now() < end, "somebody is still there");
            std::thread::yield_now();
        }
    }

    #[test]
    fn it_ends_even_if_nobody_read_and_even_if_it_never_stops_writing() {
        let mut session = shell("yes");
        assert!(session.wait_within(Duration::from_millis(100)).unwrap().is_none());
        assert!(!session.kill().unwrap().success());
        let mut session = shell("head -c 100000 /dev/zero | tr '\\0' x");
        assert!(session.wait_within(LONG).unwrap().unwrap().success());
    }

    #[test]
    fn a_program_that_is_not_there_is_an_error_and_not_a_session() {
        let problem = Session::start(&mut Command::new("/nowhere/at/all"), Size::USUAL).unwrap_err();
        assert_eq!(problem.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn waiting_has_a_limit() {
        let session = shell("sleep 1000");
        let start = Instant::now();
        assert_eq!(session.read_within(&mut [0; 10], Duration::from_millis(50)).unwrap(), None);
        assert!(start.elapsed() >= Duration::from_millis(50));
    }
}
