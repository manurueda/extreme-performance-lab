//! One command on another machine.

use crate::hosts::Host;
use crate::pack;
use crate::ssh::{PATIENCE, Ssh, quote};
use anyhow::{Context, Result, bail};
use cc_cache::Cache;
use cc_cache::files::{Input, Patterns, output};
use lab_core::RunId;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// What somebody wants to run there.
#[derive(Debug, Clone)]
pub struct Job {
    /// The folder here where its files are, and where what it makes goes.
    pub folder: PathBuf,
    /// The program and its arguments, without any shell in between.
    pub command: Vec<String>,
    /// The files that it reads, as patterns of [`cc_cache::files::Patterns`]. The other machine gets nothing else.
    pub inputs: Vec<String>,
    /// What it makes: files or folders.
    pub outputs: Vec<String>,
    /// Variables of here that it gets.
    pub env: Vec<String>,
    /// How long it has.
    pub time: Duration,
}

/// Where the time went. By the clock of this machine.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Times {
    /// Until the shell there answered.
    pub connect_ms: f64,
    /// Saying which files, sending those that were missing, and putting all of them in their place.
    pub prepare_ms: f64,
    /// Of that, only sending.
    pub send_ms: f64,
    /// What the command took, and what its last word needed to get here.
    pub command_ms: f64,
    /// Bringing back what it made, comparing it, and cleaning up there.
    pub receive_ms: f64,
    /// Everything.
    pub total_ms: f64,
    /// How large what was sent is.
    pub sent_bytes: u64,
    /// How large all the inputs are.
    pub input_bytes: u64,
    /// How large what came back is, with what it printed.
    pub received_bytes: u64,
}

/// How it went.
#[derive(Debug, Clone, Serialize)]
pub struct Answer {
    /// What the command ended with.
    pub code: i32,
    /// Whether we ended it because its time was over.
    pub late: bool,
    /// Outputs that it did not make.
    pub missing: Vec<String>,
    /// What there is to know.
    pub notes: Vec<String>,
    /// Where the time went.
    pub times: Times,
}

pub(crate) fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

/// A job whose files have been read.
#[derive(Debug)]
pub(crate) struct Ready {
    pub folder: PathBuf,
    pub files: Vec<Input>,
    pub outputs: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub notes: Vec<String>,
}

impl Job {
    /// Reads its files and its variables.
    pub(crate) fn ready(&self) -> Result<Ready> {
        if self.command.first().is_none_or(String::is_empty) {
            bail!("there is no command");
        }
        // `env` runs it there, and would take this for a variable.
        if self.command[0].contains('=') || self.command[0].starts_with('-') {
            bail!("`{}` is not the name of a program", self.command[0]);
        }
        let folder = std::fs::canonicalize(&self.folder).with_context(|| self.folder.display().to_string())?;
        let found = Patterns::new(&self.inputs)?.read(&folder)?;
        let outputs = self.outputs.iter().map(|said| output(said)).collect::<Result<BTreeSet<_>>>()?;
        let mut notes: Vec<_> = found.empty.iter().map(|said| format!("no file is like the input `{said}`")).collect();
        let mut env = BTreeMap::new();
        for name in &self.env {
            match std::env::var(name) {
                Ok(value) => drop(env.insert(name.clone(), value)),
                Err(std::env::VarError::NotPresent) => notes.push(format!("the variable {name} is not set here")),
                Err(_) => bail!("the variable {name} is not text"),
            }
        }
        Ok(Ready { folder, files: found.files, outputs: outputs.into_iter().collect(), env, notes })
    }

    /// Runs it there, and puts what it makes in its place here. What the command prints goes to `out`, and to our
    /// standard error, while it runs.
    pub fn run(&self, ssh: &Ssh, host: &Host, out: &mut dyn Write) -> Result<Answer> {
        let ready = self.ready()?;
        self.send(ssh, host, &ready, &ready.folder, Some(out))
    }

    /// Runs it with these files, and puts what it makes in `to`. If nobody listens, what it prints goes nowhere.
    pub(crate) fn send(
        &self,
        ssh: &Ssh,
        host: &Host,
        ready: &Ready,
        to: &Path,
        mut out: Option<&mut dyn Write>,
    ) -> Result<Answer> {
        let mut nobody = std::io::sink();
        let live = out.is_some();
        for _ in 0..2 {
            let out: &mut dyn Write = match &mut out {
                Some(out) => *out,
                None => &mut nobody,
            };
            if let Some(answer) = self.once(ssh, host, ready, to, out, live)? {
                return Ok(answer);
            }
        }
        bail!("the content that {} keeps was damaged, and it was again after sending it", host.address)
    }

    /// Nothing if what the other machine kept was damaged. It has been deleted, so the next time it is sent.
    fn once(
        &self,
        ssh: &Ssh,
        host: &Host,
        ready: &Ready,
        to: &Path,
        out: &mut dyn Write,
        live: bool,
    ) -> Result<Option<Answer>> {
        let start = Instant::now();
        let mut times = Times { input_bytes: ready.files.iter().map(|file| file.bytes).sum(), ..Default::default() };
        let meta = pack::meta(host, &ready.files, &ready.outputs, &self.command, &ready.env)?;
        let limit = self.time.as_secs_f64().ceil().max(1.0) as u64;
        let script = format!(
            "ID={}\nBASE={}\nMETA={}\nLIMIT={limit}\n{}",
            quote(RunId::fresh().as_str()),
            quote(&host.folder),
            meta.len(),
            include_str!("run.sh")
        );
        let mut talk = ssh.talk(host, &script, live)?;
        let mut nobody = std::io::sink();
        expect(&talk.hear(&mut nobody)?, "ready")?;
        times.connect_ms = ms(start);

        let prepare = Instant::now();
        talk.send(&meta)?;
        times.sent_bytes = meta.len() as u64;
        let missing = talk.hear(&mut nobody)?;
        let many: usize = missing
            .strip_prefix("missing ")
            .and_then(|many| many.parse().ok())
            .filter(|many| *many <= ready.files.len())
            .context("the other machine does not say what is missing")?;
        let missing = (0..many).map(|_| talk.line()).collect::<Result<BTreeSet<_>>>()?;
        if !missing.is_empty() {
            let (mut contents, bytes) = pack::contents(&ready.folder, &ready.files, &missing)?;
            let send = Instant::now();
            // If it stops listening, it says why, and that is what `hear` finds.
            let sent = talk.send(format!("{bytes}\n").as_bytes()).and_then(|()| talk.send_all(&mut contents));
            times.sent_bytes += bytes;
            times.send_ms = ms(send);
            if let Err(why) = sent {
                return Err(talk.hear(&mut nobody).err().unwrap_or(why));
            }
        }
        match talk.hear(&mut nobody)?.as_str() {
            "damaged" => return Ok(None),
            other => expect(other, "start")?,
        }
        times.prepare_ms = ms(prepare);

        let command = Instant::now();
        // A command can be silent for all of its time. After that, the other side has to say something.
        talk.wait_at_most(self.time + PATIENCE);
        let done = talk.hear(out)?;
        times.command_ms = ms(command);
        talk.wait_at_most(PATIENCE);
        let words: Vec<_> = done.split(' ').collect();
        let (code, late) = match words.as_slice() {
            ["done", code, late] => (code.parse().context("the exit code is not a number")?, *late == "late"),
            _ => bail!("the other machine does not say how it ended"),
        };

        let receive = Instant::now();
        let place = tempfile::tempdir()?;
        let shelf = Cache::open(place.path().join("shelf"))?;
        let made = pack::outputs(&mut talk, &ready.outputs, &shelf)?;
        shelf.put_back(to, &made)?;
        let missing: Vec<_> =
            ready.outputs.iter().filter(|one| !made.iter().any(|made| made.path == **one)).cloned().collect();
        times.received_bytes = talk.received;
        let mut notes = ready.notes.clone();
        if !talk.goodbye()? {
            notes.push("the other machine did not say goodbye well: something can be left there".to_owned());
        }
        times.receive_ms = ms(receive);
        times.total_ms = ms(start);
        Ok(Some(Answer { code, late, missing, notes, times }))
    }
}

fn expect(said: &str, word: &str) -> Result<()> {
    if said == word {
        return Ok(());
    }
    bail!("the other machine said `{said}` and not `{word}`")
}
