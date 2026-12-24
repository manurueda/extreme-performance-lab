//! Runs a command to its end, hears all that it says, and leaves nothing behind.
//!
//! The command and all that it starts are one group. When it ends, what is left of the group ends too, because a result
//! is whole when the command says that it has finished. If we die, whatever the way, a guard ends the group: it waits for
//! the other end of a pipe that only we have.

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};
use std::io::{ErrorKind, PipeReader, Read, Result, Write};
use std::os::fd::AsFd;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

/// How long somebody has to end by themselves, once told, and how long we go on listening after the end.
const GRACE: Duration = Duration::from_secs(2);

/// What a command said on one side.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Said {
    /// The beginning, until the limit.
    pub bytes: Vec<u8>,
    /// Whether that is all.
    pub whole: bool,
}

/// How a command ended.
#[derive(Debug, Clone)]
pub struct Ended {
    /// With what.
    pub status: ExitStatus,
    /// Whether we ended it because its time was over.
    pub late: bool,
    /// How long it took.
    pub took: Duration,
    /// Its standard output.
    pub stdout: Said,
    /// Its standard error.
    pub stderr: Said,
}

impl Ended {
    /// The exit code as a shell says it: 128 and the signal, if it was one.
    pub fn code(&self) -> i32 {
        self.status.code().unwrap_or_else(|| 128 + self.status.signal().unwrap_or(0))
    }
}

/// What a command may take.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// How long. Nothing: as long as it wants.
    pub time: Option<Duration>,
    /// How much we keep of what it says on each side. The rest still goes to whoever is watching.
    pub said: usize,
}

/// Who watches while it runs. If they stop listening, the command goes on.
pub struct Watch<'a> {
    /// Gets its standard output.
    pub stdout: &'a mut dyn Write,
    /// Gets its standard error.
    pub stderr: &'a mut dyn Write,
}

impl std::fmt::Debug for Watch<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Watch")
    }
}

/// Ends the group of a command if we die.
#[derive(Debug)]
pub struct Guard(Child);

impl Guard {
    /// Watches over the group of this process, which is the first one of it.
    pub fn over(pid: u32) -> Result<Self> {
        // `read` ends when nobody has the other end of the pipe.
        let script = r#"read -r _; kill -s TERM -- "-$1"; sleep 1; kill -s KILL -- "-$1""#;
        let mut guard = Command::new("/bin/sh");
        guard.args(["-c", script, "guard", &pid.to_string()]).env_clear().env("PATH", "/usr/bin:/bin");
        // A Ctrl-C for us is not for it: it still has something to do.
        guard.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0);
        Ok(Self(guard.spawn()?))
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The group that a child started.
fn group(child: &Child) -> Option<Pid> {
    i32::try_from(child.id()).ok().and_then(Pid::from_raw)
}

/// Runs it with nothing on its standard input.
pub fn run(command: &mut Command, limits: Limits, watch: &mut Watch<'_>) -> Result<Ended> {
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).process_group(0);
    let start = Instant::now();
    let mut child = command.spawn()?;
    let result = listen(&mut child, limits, watch, start);
    // Whatever happened, nobody stays. Nobody has asked for its exit yet, so its number is still its own.
    if let Some(group) = group(&child) {
        let _ = kill_process_group(group, Signal::KILL);
    }
    let status = child.wait()?;
    let (late, took, [stdout, stderr]) = result?;
    Ok(Ended { status, late, took, stdout, stderr })
}

fn listen(
    child: &mut Child,
    limits: Limits,
    watch: &mut Watch<'_>,
    start: Instant,
) -> Result<(bool, Duration, [Said; 2])> {
    let _guard = Guard::over(child.id())?;
    let pid = group(child).ok_or(ErrorKind::NotFound)?;
    // This pipe closes when the command has ended, so that we can wait for that and for what it says at the same time.
    let (ended, still_here) = std::io::pipe()?;
    std::thread::Builder::new().name("waits".to_owned()).spawn(move || {
        let how = WaitIdOptions::EXITED | WaitIdOptions::NOWAIT;
        while matches!(waitid(WaitId::Pid(pid), how), Err(rustix::io::Errno::INTR)) {}
        drop(still_here);
    })?;

    let mut stdout = child.stdout.take().map(|pipe| PipeReader::from(std::os::fd::OwnedFd::from(pipe)));
    let mut stderr = child.stderr.take().map(|pipe| PipeReader::from(std::os::fd::OwnedFd::from(pipe)));
    let mut said = [Said { bytes: Vec::new(), whole: true }, Said { bytes: Vec::new(), whole: true }];
    let (mut late, mut told, mut took) = (false, None::<Instant>, None::<Duration>);
    let mut over = None::<Instant>;
    let mut piece = vec![0; 1 << 16];
    while stdout.is_some() || stderr.is_some() || took.is_none() {
        let now = Instant::now();
        // The next thing that has to happen if nobody says anything.
        let next = match (over, told, limits.time) {
            (Some(over), _, _) => Some(over + GRACE),
            (None, Some(told), _) => Some(told + GRACE),
            (None, None, Some(time)) => Some(start + time),
            (None, None, None) => None,
        };
        if next.is_some_and(|next| now >= next) {
            if over.is_some() {
                // Somebody left the group and still holds the pipe. What they say is not of the command.
                break;
            }
            let signal = if told.is_some() { Signal::KILL } else { Signal::TERM };
            let _ = kill_process_group(pid, signal);
            late = true;
            told = Some(now);
            continue;
        }
        let wait = next.map(|next| next - now);
        let wait = wait.map(|wait| Timespec { tv_sec: wait.as_secs() as i64, tv_nsec: wait.subsec_nanos().into() });

        let mut ready = [false; 3];
        {
            let sides = [stdout.as_ref(), stderr.as_ref(), over.is_none().then_some(&ended)];
            let (mut which, mut fds) = (Vec::new(), Vec::new());
            for (at, pipe) in sides.into_iter().enumerate() {
                if let Some(pipe) = pipe {
                    which.push(at);
                    fds.push(PollFd::from_borrowed_fd(pipe.as_fd(), PollFlags::IN));
                }
            }
            match poll(&mut fds, wait.as_ref()) {
                Ok(_) | Err(rustix::io::Errno::INTR) => {}
                Err(problem) => return Err(problem.into()),
            }
            for (at, fd) in which.into_iter().zip(&fds) {
                ready[at] = !fd.revents().is_empty();
            }
        }
        if ready[0] && !hear(&mut stdout, &mut piece, &mut said[0], limits.said, watch.stdout)? {
            stdout = None;
        }
        if ready[1] && !hear(&mut stderr, &mut piece, &mut said[1], limits.said, watch.stderr)? {
            stderr = None;
        }
        if ready[2] {
            took = Some(start.elapsed());
            over = Some(Instant::now());
            // Those that it left behind.
            let _ = kill_process_group(pid, Signal::KILL);
        }
    }
    Ok((late, took.unwrap_or_else(|| start.elapsed()), said))
}

/// Reads one piece. Says whether there can be more.
fn hear(
    from: &mut Option<PipeReader>,
    piece: &mut [u8],
    said: &mut Said,
    most: usize,
    to: &mut dyn Write,
) -> Result<bool> {
    let Some(pipe) = from else { return Ok(false) };
    let read = match pipe.read(piece) {
        Ok(0) => return Ok(false),
        Ok(read) => read,
        Err(problem) if problem.kind() == ErrorKind::Interrupted => return Ok(true),
        Err(problem) => return Err(problem),
    };
    let room = most.saturating_sub(said.bytes.len()).min(read);
    said.bytes.extend_from_slice(&piece[..room]);
    said.whole &= room == read;
    // If they do not listen any more, that is their business.
    let _ = to.write_all(&piece[..read]).and_then(|()| to.flush());
    Ok(true)
}

/// Runs something small that only has to say something, such as its version.
pub fn ask(command: &mut Command, time: Duration) -> Result<Ended> {
    let limits = Limits { time: Some(time), said: 1 << 20 };
    run(command, limits, &mut Watch { stdout: &mut std::io::sink(), stderr: &mut std::io::sink() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(script: &str, limits: Limits) -> Ended {
        let mut watch = Watch { stdout: &mut std::io::sink(), stderr: &mut std::io::sink() };
        run(Command::new("/bin/sh").args(["-c", script]), limits, &mut watch).unwrap()
    }

    const FREE: Limits = Limits { time: None, said: 1 << 20 };

    #[test]
    fn it_hears_everything_and_the_code() {
        let ended = sh("echo out; echo err >&2; exit 7", FREE);
        assert_eq!((ended.code(), ended.late), (7, false));
        assert_eq!((ended.stdout.bytes.as_slice(), ended.stderr.bytes.as_slice()), (&b"out\n"[..], &b"err\n"[..]));
        assert_eq!(sh("kill -s KILL $$", FREE).code(), 137);
        let large = sh("head -c 3000000 /dev/zero", Limits { said: 1000, ..FREE });
        assert_eq!((large.stdout.bytes.len(), large.stdout.whole), (1000, false));
    }

    #[test]
    fn time_is_over_even_for_whoever_does_not_listen() {
        let limits = Limits { time: Some(Duration::from_millis(200)), ..FREE };
        let start = Instant::now();
        let ended = sh("trap '' TERM; while :; do sleep 0.1; done", limits);
        assert!(ended.late && start.elapsed() < Duration::from_secs(20));
        assert_ne!(ended.code(), 0);
    }

    #[test]
    fn nobody_stays_behind() {
        let start = Instant::now();
        let ended = sh("sleep 300 & echo $!", FREE);
        assert_eq!(ended.code(), 0);
        assert!(start.elapsed() < Duration::from_secs(60));
        let pid: i32 = String::from_utf8(ended.stdout.bytes).unwrap().trim().parse().unwrap();
        gone(pid);
    }

    /// Waits until a process is not there. A dead one that nobody has asked for yet counts as gone.
    fn gone(pid: i32) {
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            let state = Command::new("ps").args(["-o", "stat=", "-p", &pid.to_string()]).output().unwrap();
            let state = String::from_utf8_lossy(&state.stdout).trim().to_owned();
            if state.is_empty() || state.starts_with('Z') {
                return;
            }
            assert!(Instant::now() < until, "{pid} is still there: {state}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_guard_without_anybody_ends_the_group() {
        let mut child = Command::new("/bin/sleep").arg("300").process_group(0).spawn().unwrap();
        let mut guard = Guard::over(child.id()).unwrap();
        // What happens when we die: our end of the pipe closes.
        drop(guard.0.stdin.take());
        assert_eq!(child.wait().unwrap().signal(), Some(15));
        guard.0.wait().unwrap();
    }
}
