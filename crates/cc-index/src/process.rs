//! Other programs, with a limit for how long they run and how much they say.

use anyhow::{Context, Result, bail};
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// The most that a program may print.
const LARGEST: u64 = 256 * 1024 * 1024;

/// A program with its children. All of them end when this goes.
pub struct Group(pub Child);

impl Group {
    /// Starts it in a group of its own.
    pub fn start(command: &mut Command) -> std::io::Result<Self> {
        command.process_group(0).spawn().map(Self)
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        // While nobody has waited for it, its number is of nobody else.
        if let (Ok(None), Some(group)) = (self.0.try_wait(), rustix::process::Pid::from_raw(self.0.id() as i32)) {
            let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// What a program did.
#[derive(Debug)]
pub struct Done {
    /// What it printed.
    pub out: Vec<u8>,
    /// From starting it until its output ended.
    pub took: Duration,
}

/// Runs a program until it ends, or stops it.
pub fn run(command: &mut Command, limit: Duration) -> Result<Done> {
    let name = command.get_program().to_string_lossy().into_owned();
    let started = Instant::now();
    let mut group = Group::start(command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()))
        .with_context(|| format!("{name} cannot be started"))?;
    let out = group.0.stdout.take().context("it has a standard output")?;
    let mut errors = group.0.stderr.take().context("it has a standard error")?;
    let (tell, hear) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let read = out.take(LARGEST).read_to_end(&mut bytes);
        let _ = tell.send((read.map(|_| bytes), started.elapsed()));
    });
    let errors = std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = errors.by_ref().take(8 * 1024).read_to_end(&mut text);
        // What is behind is read too, so that it does not wait for somebody to read it.
        let _ = std::io::copy(&mut errors, &mut std::io::sink());
        String::from_utf8_lossy(&text).trim().to_owned()
    });
    let Ok((out, took)) = hear.recv_timeout(limit) else { bail!("{name} did not end in {} s", limit.as_secs_f64()) };
    let out = out.with_context(|| name.clone())?;
    if out.len() as u64 == LARGEST {
        bail!("{name} says more than {LARGEST} bytes");
    }
    let status = loop {
        match group.0.try_wait().with_context(|| name.clone())? {
            Some(status) => break status,
            None if started.elapsed() > limit => bail!("{name} did not end in {} s", limit.as_secs_f64()),
            None => std::thread::sleep(Duration::from_millis(1)),
        }
    };
    let Some(code) = status.code() else { bail!("{name}: {status}") };
    // 1 is what the ones that search say when there is nothing.
    if code > 1 {
        bail!("{name}: {status}: {}", errors.join().unwrap_or_default());
    }
    Ok(Done { out, took })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(script: &str, limit: Duration) -> Result<Done> {
        run(Command::new("/bin/sh").args(["-c", script]), limit)
    }

    #[test]
    fn it_ends_or_it_is_stopped() {
        let minute = Duration::from_secs(60);
        let done = sh("echo hello; exit 1", minute).unwrap();
        assert_eq!(done.out, b"hello\n");
        assert!(sh("echo why >&2; exit 3", minute).unwrap_err().to_string().contains("why"));
        let started = Instant::now();
        // The one that it starts has our pipe too, and ends as well.
        assert!(sh("sleep 100 & sleep 100", Duration::from_millis(200)).is_err());
        assert!(started.elapsed() < Duration::from_secs(50));
        assert!(run(&mut Command::new("/nowhere/at/all"), minute).is_err());
    }
}
