//! Runs a command, or gives what it made the last time.

use crate::key::{Ask, Key, Snapshot, changes};
use crate::process::{self, Ended, Limits, Watch};
use crate::shelf::{Cache, Kept, Line, Lock, SAID, There, VERSION};
use anyhow::{Context, Result};
use serde::Serialize;
use std::hash::{BuildHasher, Hasher};
use std::process::Command;
use std::time::{Duration, Instant};

/// What the holder of a turn writes when its result was not kept.
const NOT_KEPT: &[u8] = b"not kept";
const WORKING: &[u8] = b"working";

/// How somebody wants it to run.
#[derive(Debug, Clone, Copy)]
pub struct How {
    /// Keep a result that is a failure too.
    pub keep_failures: bool,
    /// One of every so many hits runs again, to compare. 0 is never.
    pub check_every: u32,
    /// What it prints can be different each time, such as a duration. Only the files and the exit code are compared.
    pub any_text: bool,
    /// How long the command may take.
    pub time: Option<Duration>,
}

impl Default for How {
    fn default() -> Self {
        Self { keep_failures: false, check_every: 50, any_text: false, time: None }
    }
}

/// Where a result came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// It was there.
    Hit,
    /// It was not, and the command ran.
    Miss,
    /// It was there, the command ran again to compare, and made the same.
    Checked,
    /// It was there, the command ran again, and made something else. The key is off now.
    Differs,
    /// The key is off, so the command ran.
    Off,
}

impl State {
    /// One word.
    pub fn word(self) -> &'static str {
        match self {
            Self::Hit => "hit",
            Self::Miss => "miss",
            Self::Checked => "checked",
            Self::Differs => "differs",
            Self::Off => "off",
        }
    }
}

/// How it went.
#[derive(Debug, Clone, Serialize)]
pub struct Answer {
    /// Where the result came from.
    pub state: State,
    /// The key.
    pub key: String,
    /// What the command ended with, now or then.
    pub code: i32,
    /// Whether whoever asks next finds it.
    pub kept: bool,
    /// What there is to know: what changed since the last time, why it was not kept, what somebody forgot.
    pub notes: Vec<String>,
    /// How long everything took.
    pub took_ms: f64,
    /// How long the command took, now or then.
    pub command_ms: f64,
}

/// What would happen, without running anything.
#[derive(Debug, Clone, Serialize)]
pub struct Explanation {
    /// `hit`, `miss` or `off`.
    pub state: State,
    /// The key.
    pub key: String,
    /// Why.
    pub why: Vec<String>,
    /// Everything that is in the key, by its name.
    pub parts: Vec<String>,
}

fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

impl Cache {
    /// Gives the result of a command: what it made the last time that everything was like now, or what it makes now.
    pub fn run(&self, ask: &Ask, how: How, watch: &mut Watch<'_>) -> Result<Answer> {
        let start = Instant::now();
        let before = ask.snapshot(&self.sealer)?;
        let mut going = Going { cache: self, ask, how, before: &before, notes: before.warnings.clone() };
        let (state, kept, code, command_ms) = going.whole(watch)?;
        let took_ms = ms(start.elapsed());
        let not_kept = match &kept {
            Ok(()) => None,
            Err(why) => Some(why.split(':').next().unwrap_or_default().to_owned()),
        };
        let mut notes = going.notes;
        if let Err(why) = &kept {
            notes.push(format!("not kept: {why}"));
        }
        let line =
            Line { at: jiff::Timestamp::now(), how: state.word().to_owned(), took_ms, was_ms: command_ms, not_kept };
        if let Err(why) = self.in_use().and_then(|_use| self.log(&line)) {
            notes.push(format!("the statistics do not have this one: {why:#}"));
        }
        Ok(Answer { state, key: before.key.id, code, kept: kept.is_ok(), notes, took_ms, command_ms })
    }

    /// Says what would happen, and what changed since the last time.
    pub fn explain(&self, ask: &Ask) -> Result<Explanation> {
        let snapshot = ask.snapshot(&self.sealer)?;
        let mut why = snapshot.warnings.clone();
        let state = if let Some(reason) = self.is_off(&snapshot.key.id) {
            why.push(reason);
            State::Off
        } else {
            match self.look(&snapshot.key.id) {
                There::Whole(kept) => {
                    why.push(format!("it ran at {:.0} and took {:.0} ms", kept.at, kept.took_ms));
                    State::Hit
                }
                There::Damaged(reason) => {
                    why.push(reason);
                    State::Miss
                }
                There::Nothing => {
                    why.extend(self.since_last(&snapshot.key));
                    State::Miss
                }
            }
        };
        let parts = snapshot.key.parts.keys().cloned().collect();
        Ok(Explanation { state, key: snapshot.key.id, why, parts })
    }

    /// Which part of the key is another one than the last time.
    fn since_last(&self, key: &Key) -> Vec<String> {
        match self.last_asked(&key.question) {
            None => vec!["nobody has asked for this command in this folder before".to_owned()],
            Some(last) if last == key.parts => {
                vec!["nothing changed: the last time it was not kept, or it has been deleted".to_owned()]
            }
            Some(last) => changes(&last, &key.parts),
        }
    }
}

/// One command that somebody waits for.
struct Going<'a> {
    cache: &'a Cache,
    ask: &'a Ask,
    how: How,
    before: &'a Snapshot,
    notes: Vec<String>,
}

/// Where it came from, whether it is kept, what it ended with and what the command took.
type Done = (State, Result<(), String>, i32, f64);

impl Going<'_> {
    fn whole(&mut self, watch: &mut Watch<'_>) -> Result<Done> {
        let (cache, key) = (self.cache, &self.before.key);
        if let Some(why) = cache.is_off(&key.id) {
            self.notes.push(why);
            return self.work(State::Off, watch);
        }
        if let Some(done) = self.replay(watch)? {
            return Ok(done);
        }
        let changed = cache.since_last(key);
        let mut turn = cache.turn(&key.id, false)?;
        if turn.is_none() {
            // Somebody is doing it now. If they die, the turn is ours.
            let mut theirs = cache.turn(&key.id, true)?;
            if let Some(done) = self.replay(watch)? {
                self.notes.push("somebody else was doing it, and we waited".to_owned());
                return Ok(done);
            }
            let failed = theirs.as_mut().map(Lock::said).transpose()?.is_some_and(|word| word == NOT_KEPT);
            // If theirs cannot be kept, ours cannot either. Then nobody waits for anybody.
            turn = if failed { None } else { theirs };
        } else if let Some(done) = self.replay(watch)? {
            // They finished between our first look and our turn.
            return Ok(done);
        }
        self.notes.extend(changed);
        if let Some(turn) = &mut turn {
            turn.say(WORKING)?;
        }
        let done = self.work(State::Miss, watch);
        if let Some(turn) = turn.as_mut().filter(|_| !matches!(done, Ok((_, Ok(()), ..)))) {
            turn.say(NOT_KEPT)?;
        }
        done
    }

    /// Gives what is there, if it is there and whole.
    fn replay(&mut self, watch: &mut Watch<'_>) -> Result<Option<Done>> {
        let in_use = self.cache.in_use()?;
        let kept = match self.cache.look(&self.before.key.id) {
            There::Whole(kept) => kept,
            There::Nothing => return Ok(None),
            There::Damaged(why) => {
                self.notes.push(why);
                self.cache.drop_entry(&self.before.key.id)?;
                return Ok(None);
            }
        };
        if self.check_this_one() {
            drop(in_use);
            return self.check(&kept, watch).map(Some);
        }
        let read = || -> Result<_> {
            let printed = (self.cache.printed(&kept.stdout)?, self.cache.printed(&kept.stderr)?);
            self.cache.put_back(&self.before_folder()?, &kept.outputs)?;
            Ok(printed)
        };
        match read() {
            Ok((stdout, stderr)) => {
                // Whoever does not listen has gone, and that changes nothing.
                let _ = watch.stdout.write_all(&stdout).and_then(|()| watch.stdout.flush());
                let _ = watch.stderr.write_all(&stderr).and_then(|()| watch.stderr.flush());
                Ok(Some((State::Hit, Ok(()), kept.code, kept.took_ms)))
            }
            Err(why) => {
                self.notes.push(format!("what was kept cannot be used: {why:#}"));
                self.cache.drop_entry(&self.before.key.id)?;
                Ok(None)
            }
        }
    }

    fn before_folder(&self) -> Result<std::path::PathBuf> {
        std::fs::canonicalize(&self.ask.folder).with_context(|| self.ask.folder.display().to_string())
    }

    /// Draws whether this hit is one of those that run again.
    fn check_this_one(&self) -> bool {
        match self.how.check_every {
            0 => false,
            every => std::hash::RandomState::new().build_hasher().finish().is_multiple_of(u64::from(every)),
        }
    }

    /// Runs the command again although it is there, and compares.
    fn check(&mut self, kept: &Kept, watch: &mut Watch<'_>) -> Result<Done> {
        let ended = self.start(watch)?;
        let (code, took) = (ended.code(), ms(ended.took));
        let in_use = self.cache.in_use()?;
        let fresh = match self.keepable(&ended, true).and_then(|()| self.unchanged()) {
            Ok(()) => self.entry(&ended, false)?,
            Err(why) => {
                self.notes.push(format!("it ran again to compare, and says nothing: {why}"));
                return Ok((State::Checked, Ok(()), code, took));
            }
        };
        let fresh = match fresh {
            Ok(fresh) => fresh,
            Err(why) => Kept { outputs: Vec::new(), command: why, ..kept.clone() },
        };
        let mut differs = Vec::new();
        if fresh.code != kept.code {
            differs.push(format!("it ended with {} and not with {}", fresh.code, kept.code));
        }
        for output in kept.outputs.iter().filter(|one| !fresh.outputs.contains(one)) {
            differs.push(format!("{} is not the same", output.path));
        }
        for output in fresh.outputs.iter().filter(|one| !kept.outputs.iter().any(|old| old.path == one.path)) {
            differs.push(format!("{} was not there", output.path));
        }
        if !self.how.any_text && fresh.stdout != kept.stdout {
            differs.push("its standard output is not the same".to_owned());
        }
        if differs.is_empty() {
            self.notes.push("it ran again to compare, and made the same".to_owned());
            return Ok((State::Checked, Ok(()), code, took));
        }
        differs.truncate(5);
        let why = format!(
            "THE SAME KEY MADE SOMETHING ELSE, and is off from now on: {}. Something that it depends on is not in the \
             key, or the command never makes the same twice",
            differs.join(", ")
        );
        self.cache.turn_off(&self.before.key.id, &why)?;
        drop(in_use);
        self.notes.push(why);
        Ok((State::Differs, Err("the key is off".to_owned()), code, took))
    }

    /// Runs the command, and keeps what it made if it can be used again.
    fn work(&mut self, state: State, watch: &mut Watch<'_>) -> Result<Done> {
        let ended = self.start(watch)?;
        let done = |kept| Ok((state, kept, ended.code(), ms(ended.took)));
        if state == State::Off {
            return done(Err("the key is off".to_owned()));
        }
        // The command has run, and its result is right for whoever waits, also if the disk of the cache is full.
        let keep = || -> Result<Result<(), String>> {
            let _in_use = self.cache.in_use()?;
            self.cache.remember_asked(&self.before.key)?;
            if let Err(why) = self.keepable(&ended, false) {
                return Ok(Err(why));
            }
            let kept = match self.entry(&ended, true)? {
                Ok(kept) => kept,
                Err(why) => return Ok(Err(why)),
            };
            // After reading the outputs, so that nothing changes behind our back.
            if let Err(why) = self.unchanged() {
                return Ok(Err(why));
            }
            self.cache.keep(&kept)?;
            Ok(Ok(()))
        };
        let kept = keep().unwrap_or_else(|why| Err(format!("the cache cannot write: {why:#}")));
        done(kept)
    }

    fn start(&self, watch: &mut Watch<'_>) -> Result<Ended> {
        let mut command = Command::new(&self.before.program);
        std::os::unix::process::CommandExt::arg0(&mut command, &self.ask.command[0]);
        command.args(&self.ask.command[1..]).current_dir(self.before_folder()?).env_clear().envs(&self.before.env);
        let limits = Limits { time: self.how.time, said: SAID };
        process::run(&mut command, limits, watch).with_context(|| format!("`{}` does not start", self.ask.command[0]))
    }

    /// Whether a result can be used again, and if not, why.
    fn keepable(&self, ended: &Ended, failures_too: bool) -> Result<(), String> {
        if ended.late {
            return Err("its time was over".to_owned());
        }
        if ended.status.code().is_none() {
            return Err("somebody stopped it".to_owned());
        }
        if ended.code() != 0 && !self.how.keep_failures && !failures_too {
            return Err("it failed".to_owned());
        }
        if !ended.stdout.whole || !ended.stderr.whole {
            return Err("it printed too much".to_owned());
        }
        Ok(())
    }

    /// Whether everything that it depends on is still as it was before it ran.
    fn unchanged(&self) -> Result<(), String> {
        let after = self.ask.snapshot(&self.cache.sealer).map_err(|why| format!("an input changed: {why:#}"))?;
        let mut changed = after.since(self.before);
        if changed.is_empty() {
            return Ok(());
        }
        changed.truncate(5);
        Err(format!("an input changed: {}", changed.join(", ")))
    }

    /// What it made. If something is missing, that is why it cannot be kept.
    fn entry(&self, ended: &Ended, keep: bool) -> Result<Result<Kept, String>> {
        let (outputs, missing) = self.cache.collect(&self.before_folder()?, &self.before.outputs, keep)?;
        if !missing.is_empty() && ended.code() == 0 {
            return Ok(Err(format!("an output is missing: {}", missing.join(", "))));
        }
        let print = |bytes: &[u8]| -> Result<_> {
            if keep {
                return self.cache.put(&mut &*bytes);
            }
            Ok(crate::shelf::Blob { sha: lab_core::private::sha256(bytes), bytes: bytes.len() as u64 })
        };
        Ok(Ok(Kept {
            v: VERSION,
            key: self.before.key.id.clone(),
            command: lab_core::private::scrub(&self.ask.command.join(" ")),
            code: ended.code(),
            stdout: print(&ended.stdout.bytes)?,
            stderr: print(&ended.stderr.bytes)?,
            outputs,
            at: jiff::Timestamp::now(),
            took_ms: ms(ended.took),
        }))
    }
}
