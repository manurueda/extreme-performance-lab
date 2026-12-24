//! Programs that we start: with a limit, always waited for, and not left behind.

use anyhow::Context as _;
use std::io::Read;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

/// How much of what a program says we keep.
const LARGEST: usize = 256 << 20;

/// How a program ended.
#[derive(Debug)]
pub struct Ended {
    /// What it ended with.
    pub status: ExitStatus,
    /// What it said.
    pub out: Vec<u8>,
    /// What it complained about.
    pub err: String,
    /// How long it took, from before it was there until it had said everything.
    pub took: Duration,
}

impl Ended {
    /// What it said, if it ended well.
    pub fn good(self, what: &str) -> anyhow::Result<Self> {
        if self.status.success() {
            return Ok(self);
        }
        let why: Vec<_> = self.err.lines().filter(|line| !line.trim().is_empty()).collect();
        anyhow::bail!("{what}: {}", if why.is_empty() { self.status.to_string() } else { why.join("; ") })
    }

    /// What it said, as text without the end of its last line.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.out).trim_end().to_owned()
    }
}

/// Starts it, and waits until it ends, until the time is up, or until somebody wants us to stop.
pub fn run(command: &mut Command, limit: Duration) -> anyhow::Result<Ended> {
    let name = command.get_program().to_string_lossy().into_owned();
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let start = Instant::now();
    let mut child = command.spawn().with_context(|| format!("{name} does not start"))?;
    let (tell, heard) = mpsc::channel();
    // What has been read until now is here, so that nothing is lost if somebody else keeps a pipe open.
    let said = [Arc::<Mutex<Vec<u8>>>::default(), Arc::default()];
    let pipes = [
        child.stdout.take().map(|pipe| Box::new(pipe) as Box<dyn Read + Send>),
        child.stderr.take().map(|pipe| Box::new(pipe) as Box<dyn Read + Send>),
    ];
    for (pipe, text) in pipes.into_iter().zip(&said) {
        let (tell, text) = (tell.clone(), text.clone());
        std::thread::spawn(move || {
            let mut piece = vec![0; 64 << 10];
            let mut pipe = pipe;
            while let Some(size) = pipe.as_mut().and_then(|pipe| pipe.read(&mut piece).ok()).filter(|size| *size > 0) {
                let mut text = text.lock().unwrap_or_else(PoisonError::into_inner);
                // What is past the limit is read, so that the program can go on, and not kept.
                if text.len() + size <= LARGEST {
                    text.extend_from_slice(&piece[..size]);
                }
            }
            let _ = tell.send(());
        });
    }
    let mut missing = 2;
    let mut ended_at = None;
    while missing > 0 {
        match heard.recv_timeout(Duration::from_millis(50)) {
            Ok(()) => {
                missing -= 1;
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        // Something that it left running may still hold its pipes, and that is not a reason to wait.
        if ended_at.is_none() && child.try_wait()?.is_some() {
            ended_at = Some(Instant::now());
        }
        if ended_at.is_some_and(|ended| ended.elapsed() > Duration::from_secs(1)) {
            break;
        }
        let late = start.elapsed() > limit;
        if ended_at.is_none() && (late || crate::stop::asked()) {
            let _ = child.kill();
            child.wait()?;
            anyhow::bail!("{name} {}", if late { "took too long" } else { "was stopped" });
        }
    }
    let status = child.wait()?;
    let took = start.elapsed();
    let [out, err] = said.map(|text| std::mem::take(&mut *text.lock().unwrap_or_else(PoisonError::into_inner)));
    Ok(Ended { status, out, err: String::from_utf8_lossy(&err).into_owned(), took })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell(line: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", line]);
        command
    }

    #[test]
    fn both_pipes_are_read_whole() {
        let line = "i=0; while [ $i -lt 3000 ]; do echo 'a line that goes to one of the two'; echo other >&2; i=$((i+1)); done";
        let ended = run(&mut shell(line), Duration::from_secs(60)).unwrap();
        assert_eq!((ended.out.len(), ended.err.len()), (3000 * 35, 3000 * 6));
    }

    #[test]
    fn why_it_failed_is_what_it_said() {
        let ended = run(&mut shell("echo this is why >&2; exit 3"), Duration::from_secs(60)).unwrap();
        assert_eq!(ended.good("doing it").unwrap_err().to_string(), "doing it: this is why");
        assert!(run(&mut Command::new("/no/such/program"), Duration::from_secs(1)).is_err());
    }

    #[test]
    fn nobody_waits_forever() {
        let start = Instant::now();
        let problem = run(&mut shell("exec sleep 60"), Duration::from_millis(100)).unwrap_err();
        assert!(problem.to_string().contains("took too long"));
        // What stays behind with the pipes does not hold us.
        let ended = run(&mut shell("sleep 30 & echo done"), Duration::from_secs(20)).unwrap();
        assert!(ended.status.success());
        assert_eq!(ended.text(), "done");
        assert!(start.elapsed() < Duration::from_secs(20));
    }
}
