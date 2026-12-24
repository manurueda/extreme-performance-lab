//! One script with its files, on this machine or on another one, in the same way.

use crate::hosts::Host;
use crate::run::{Job, Ready, Times};
use crate::ssh::Ssh;
use anyhow::{Context, Result, bail};
use cc_cache::files::Input;
use cc_cache::process::{self, Limits, Watch};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;
use std::process::Command;
use std::time::Duration;
use tempfile::TempDir;

/// More than this of what a tool says is a mistake.
const MOST: u64 = 256 << 20;

/// What to run. It writes what it has to say into the folder `out`.
#[derive(Debug, Clone, Default)]
pub(crate) struct Work {
    pub script: &'static str,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    /// Only another machine needs them: here everything is in its place.
    pub files: Vec<Input>,
}

/// What came out.
#[derive(Debug)]
pub(crate) struct Ran {
    pub code: i32,
    pub late: bool,
    pub times: Times,
    /// The folder where `out` is.
    place: TempDir,
    said: String,
}

impl Work {
    /// Runs it on another machine. The files are in `stage`.
    pub fn there(&self, ssh: &Ssh, host: &Host, stage: &Path, time: Duration) -> Result<Ran> {
        let mut command: Vec<String> = ["/bin/sh", "-c", self.script, "sh"].map(str::to_owned).into();
        command.extend(self.args.iter().cloned());
        let job = Job { folder: stage.to_owned(), command, inputs: vec![], outputs: vec![], env: vec![], time };
        let ready = Ready {
            folder: stage.to_owned(),
            files: self.files.clone(),
            outputs: vec!["out".to_owned()],
            env: self.env.clone(),
            notes: Vec::new(),
        };
        let place = tempfile::tempdir()?;
        let answer = job.send(ssh, host, &ready, place.path(), None)?;
        if !answer.missing.is_empty() && !answer.late {
            bail!("the script ended with {} and said nothing", answer.code);
        }
        Ok(Ran { code: answer.code, late: answer.late, times: answer.times, place, said: String::new() })
    }

    /// Runs it here, with the environment of whoever asks.
    pub fn here(&self, time: Duration) -> Result<Ran> {
        let place = tempfile::tempdir()?;
        let mut command = Command::new("/bin/sh");
        command.args(["-c", self.script, "sh"]).args(&self.args).envs(&self.env).current_dir(place.path());
        let mut watch = Watch { stdout: &mut std::io::sink(), stderr: &mut std::io::sink() };
        let ended = process::run(&mut command, Limits { time: Some(time), said: 1 << 16 }, &mut watch)?;
        let took = ended.took.as_secs_f64() * 1000.0;
        let times = Times { command_ms: took, total_ms: took, ..Default::default() };
        let said = String::from_utf8_lossy(&ended.stderr.bytes).into_owned();
        Ok(Ran { code: ended.code(), late: ended.late, times, place, said })
    }
}

impl Ran {
    /// One of the things that it made.
    pub fn path(&self, name: &str) -> std::path::PathBuf {
        self.place.path().join("out").join(name)
    }

    /// What one of the files says. Nothing if it is not there.
    pub fn text(&self, name: &str) -> Result<String> {
        let file = match std::fs::File::open(self.path(name)) {
            Ok(file) => file,
            Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
            Err(problem) => return Err(problem).context(name.to_owned()),
        };
        let mut bytes = Vec::new();
        file.take(MOST + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MOST {
            bail!("{name} has more than {} MiB", MOST >> 20);
        }
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// The end of what it told a person, for a message.
    pub fn last_words(&self) -> String {
        let said = self.text("said").unwrap_or_default();
        end_of(if said.trim().is_empty() { &self.said } else { &said }, 30)
    }
}

/// The last lines of a text, without what looks like a secret.
pub(crate) fn end_of(text: &str, lines: usize) -> String {
    let all: Vec<_> = text.trim_end().lines().collect();
    lab_core::private::scrub(&all[all.len().saturating_sub(lines)..].join("\n"))
}
