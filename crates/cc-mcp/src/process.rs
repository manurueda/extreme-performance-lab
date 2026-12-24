//! A server that is a program of ours: lines go in, lines come out, and it ends when we do.

use crate::queue::{self, Weight};
use rustix::process::{Pid, Signal, kill_process_group};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};

/// No message is larger, unless somebody says so.
pub const LARGEST: usize = 16 * 1024 * 1024;
/// How much we keep of what it says on its standard error.
const ERRORS: usize = 4096;
/// How long it has to end by itself, and then after each signal.
const PATIENCE: Duration = Duration::from_secs(2);

/// What to start.
#[derive(Clone)]
pub struct Start {
    /// The program.
    pub command: String,
    /// Its arguments.
    pub args: Vec<String>,
    /// Its variables.
    pub env: BTreeMap<String, String>,
    /// It has only those variables, and none of ours.
    pub only_these: bool,
    /// Where it runs.
    pub folder: Option<PathBuf>,
    /// The largest message that we take from it.
    pub largest: usize,
}

/// What comes from a server.
#[derive(Debug)]
pub enum Incoming {
    /// One line, without its end.
    Line(Vec<u8>),
    /// There is no more, and why.
    End(String),
}

impl Weight for Incoming {
    fn weight(&self) -> usize {
        match self {
            Self::Line(line) => line.len(),
            Self::End(why) => why.len(),
        }
    }
}

/// A program that is running, with whatever it has started. If this goes, they are killed.
pub struct Process {
    input: Option<queue::Sender<Vec<u8>>>,
    child: Child,
    errors: Arc<Mutex<Vec<u8>>>,
}

/// How a program came to its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    /// When its input ended, as it should.
    ByItself,
    /// With a `SIGTERM`.
    Asked,
    /// With a `SIGKILL`.
    Killed,
}

impl Process {
    /// Starts one. What it says comes through the channel, and if nobody reads that, it has to wait.
    pub fn start(start: &Start) -> std::io::Result<(Self, queue::Receiver<Incoming>)> {
        let mut command = Command::new(&start.command);
        if start.only_these {
            command.env_clear();
        }
        command.args(&start.args).envs(&start.env);
        if let Some(folder) = &start.folder {
            command.current_dir(folder);
        }
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // In a group of its own, because `npx` and others start the real server as a child.
        let mut child = command.process_group(0).kill_on_drop(true).spawn()?;
        let missing = || std::io::Error::other("a pipe is missing");
        let mut stdin = child.stdin.take().ok_or_else(missing)?;
        let stdout = child.stdout.take().ok_or_else(missing)?;
        let stderr = child.stderr.take().ok_or_else(missing)?;

        let (input, mut lines) = queue::channel::<Vec<u8>>(1024);
        tokio::spawn(async move {
            while let Some(line) = lines.recv().await {
                if stdin.write_all(&line).await.is_err() || stdin.flush().await.is_err() {
                    break;
                }
            }
            // Here its input ends, which is how it knows that it has to go.
        });
        let errors = Arc::new(Mutex::new(Vec::new()));
        let mut last_words = tokio::spawn(keep_the_end(stderr, errors.clone()));
        let (tell, incoming) = queue::channel(1024);
        let largest = start.largest;
        tokio::spawn(async move {
            let mut stdout = BufReader::new(stdout);
            loop {
                let next = match read_line(&mut stdout, largest).await {
                    Ok(Some(line)) if line.iter().all(u8::is_ascii_whitespace) => continue,
                    Ok(Some(line)) => Incoming::Line(line),
                    Ok(None) => Incoming::End("it has ended".to_owned()),
                    Err(problem) => Incoming::End(problem.to_string()),
                };
                let last = matches!(next, Incoming::End(_));
                if last {
                    // So that whoever hears of its end can read its last words. A child of it can still have the pipe.
                    let _ = tokio::time::timeout(Duration::from_millis(200), &mut last_words).await;
                }
                if tell.send(next).await.is_err() || last {
                    return;
                }
            }
        });
        Ok((Self { input: Some(input), child, errors }, incoming))
    }

    /// Where to put what has to be sent.
    pub fn input(&self) -> queue::Sender<Vec<u8>> {
        self.input.clone().expect("only `stop` takes it, and that is the end")
    }

    /// Its number. Nothing if it has ended.
    pub fn number(&self) -> Option<u32> {
        self.child.id()
    }

    /// The last things that it said on its standard error, without what looks like a secret.
    pub fn last_words(&self) -> String {
        let text = self.errors.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let text = lab_core::private::scrub(&String::from_utf8_lossy(&text));
        let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
        let last = lines[lines.len().saturating_sub(3)..].join(" | ");
        let cut = last.chars().count().saturating_sub(400);
        last.chars().skip(cut).collect()
    }

    /// Ends its input and waits, then asks, and then does not ask. Whoever has an input from [`Process::input`] has to
    /// let it go before.
    pub async fn stop(mut self) -> Ending {
        self.input = None;
        if tokio::time::timeout(PATIENCE, self.child.wait()).await.is_ok() {
            return Ending::ByItself;
        }
        self.signal(Signal::TERM);
        if tokio::time::timeout(PATIENCE, self.child.wait()).await.is_ok() {
            return Ending::Asked;
        }
        self.signal(Signal::KILL);
        let _ = self.child.wait().await;
        Ending::Killed
    }

    /// To the whole group. While nobody has waited for the first one, its number is of nobody else.
    fn signal(&self, signal: Signal) {
        let group = self.child.id().and_then(|id| Pid::from_raw(i32::try_from(id).ok()?));
        if let Some(group) = group {
            let _ = kill_process_group(group, signal);
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            self.signal(Signal::KILL);
        }
    }
}

async fn keep_the_end(mut from: impl AsyncRead + Unpin, to: Arc<Mutex<Vec<u8>>>) {
    let mut some = vec![0; 4096];
    while let Ok(length @ 1..) = from.read(&mut some).await {
        let mut to = to.lock().unwrap_or_else(PoisonError::into_inner);
        to.extend_from_slice(&some[..length]);
        let extra = to.len().saturating_sub(ERRORS);
        to.drain(..extra);
    }
}

/// The next line, without its end. Nothing if there are no more. One that is larger than this is an error.
pub async fn read_line(from: &mut (impl AsyncBufRead + Unpin), largest: usize) -> std::io::Result<Option<Vec<u8>>> {
    let mut line = Vec::new();
    loop {
        let some = from.fill_buf().await?;
        if some.is_empty() {
            return Ok((!line.is_empty()).then_some(line));
        }
        let end = some.iter().position(|byte| *byte == b'\n');
        let length = end.unwrap_or(some.len());
        if line.len() + length > largest {
            return Err(std::io::Error::other(format!("a message of more than {largest} bytes")));
        }
        line.extend_from_slice(&some[..length]);
        from.consume(length + usize::from(end.is_some()));
        if end.is_some() {
            return Ok(Some(line));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(script: &str) -> Start {
        Start {
            command: "/bin/sh".into(),
            args: vec!["-c".into(), script.into()],
            env: BTreeMap::from([("WHO".into(), "me".into())]),
            only_these: true,
            folder: None,
            largest: 100,
        }
    }

    #[tokio::test]
    async fn lines_come_and_go() {
        let (process, mut incoming) = Process::start(&sh("echo $WHO $HOME; cat; echo why >&2")).unwrap();
        let line = |incoming| match incoming {
            Some(Incoming::Line(line)) => String::from_utf8(line).unwrap(),
            other => panic!("{other:?}"),
        };
        assert_eq!(line(incoming.recv().await), "me");
        process.input().send(b"hello\n\n  \nthere\n".to_vec()).await.unwrap();
        assert_eq!(line(incoming.recv().await), "hello");
        assert_eq!(line(incoming.recv().await), "there");
        assert_eq!(process.stop().await, Ending::ByItself);
        assert!(matches!(incoming.recv().await, Some(Incoming::End(_))));
    }

    #[tokio::test]
    async fn a_line_that_never_ends_is_an_end() {
        let (process, mut incoming) = Process::start(&sh("head -c 101 /dev/zero; echo last words >&2; cat")).unwrap();
        assert!(matches!(incoming.recv().await, Some(Incoming::End(why)) if why.contains("more than 100")));
        tokio::time::timeout(Duration::from_secs(20), async {
            while process.last_words() != "last words" {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn whoever_does_not_listen_is_stopped() {
        // The one behind has the same group, and would live on.
        let (process, mut incoming) =
            Process::start(&sh("trap '' TERM; sleep 100 & echo $!; while :; do sleep 100; done")).unwrap();
        let Some(Incoming::Line(line)) = incoming.recv().await else { panic!() };
        let behind = Pid::from_raw(String::from_utf8(line).unwrap().trim().parse().unwrap()).unwrap();
        assert_eq!(process.stop().await, Ending::Killed);
        tokio::time::timeout(Duration::from_secs(20), async {
            while rustix::process::test_kill_process(behind).is_ok() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
    }
}
