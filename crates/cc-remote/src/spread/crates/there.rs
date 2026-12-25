//! What another machine makes: the code of one library after another, and whether it is good here.
//!
//! It compiles the whole library again, with the same compiler and the same files. Its metadata has a hash of all that
//! the library is, so if it is the same as ours, byte for byte, both have compiled the same. Only then does its code get a
//! place here. In all other cases this machine goes on, so what is wrong is always told by the compiler of here.

use super::Floor;
use super::desk::{Taken, Theirs};
use super::here::written;
use crate::hosts::Host;
use crate::run::{Times, ms};
use crate::spread::Share;
use crate::spread::machines::Machine;
use crate::spread::work::{Ran, Work, end_of};
use crate::ssh::Ssh;
use anyhow::{Context, Result, bail};
use cc_cache::files::Input;
use memchr::memmem;
use serde::Deserialize;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

/// How many libraries at once one machine makes at most. An sshd refuses some if ten knock at the same time.
const LINES: u32 = 8;

/// A machine that fails this many times one after another gets no more.
const TIMES: u32 = 3;

/// Another machine, and how it goes with it.
pub(super) struct Other {
    pub machine: Machine,
    host: Host,
    busy: AtomicU32,
    went: Mutex<Went>,
}

#[derive(Debug, Default)]
pub(super) struct Went {
    pub share: Share,
    /// How many times it has failed since the last time that it did not.
    failed: u32,
}

impl Other {
    /// Nothing if it is this one.
    pub fn new(machine: &Machine) -> Option<Self> {
        let host = machine.host.clone()?;
        Some(Self { machine: machine.clone(), host, busy: AtomicU32::new(0), went: Mutex::default() })
    }

    /// How many libraries it makes at once.
    pub fn lines(&self) -> u32 {
        self.machine.cores.clamp(1, LINES)
    }

    pub fn went(&self) -> MutexGuard<'_, Went> {
        self.went.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn goes_on(&self) -> bool {
        self.went().share.gone.is_none()
    }

    /// Runs the compiler there, with these files and variables.
    fn run(&self, floor: &Floor<'_>, taken: &Taken, (files, env): (Vec<Input>, Vec<String>)) -> Result<Ran> {
        let busy = self.busy.fetch_add(1, Ordering::Relaxed) + 1;
        let threads = (self.machine.cores / busy).max(1);
        let mut args = vec![threads.to_string(), taken.wanted.folder.clone()];
        args.extend(env);
        args.extend([self.machine.compiler.clone(), self.machine.std.clone()]);
        args.extend(taken.wanted.library.there());
        let work = Work { script: include_str!("crates.sh"), args, files, ..Default::default() };
        let ssh = Ssh { stop: Some(taken.stop.clone()), ..floor.options.ssh.clone() };
        let ran = work.there(&ssh, &self.host, &floor.needs.stage, floor.options.time);
        self.busy.fetch_sub(1, Ordering::Relaxed);
        ran
    }
}

impl Floor<'_> {
    /// Makes one library after another there, until there are no more or the machine does not go on.
    pub fn line(&self, other: &Other) {
        while let Some(taken) = self.desk.next(|| other.goes_on()) {
            let start = Instant::now();
            let needs = match self.needs.of(&taken.wanted) {
                Ok(needs) => needs,
                Err(why) => {
                    self.desk.failed(taken.id);
                    self.stays(&taken.wanted, format!("{why:#}"));
                    continue;
                }
            };
            let ran = other.run(self, &taken, needs);
            let times = ran.as_ref().map_or(Times { total_ms: ms(start), ..Default::default() }, |ran| ran.times);
            other.went().share.add(&times);
            let Err(why) = ran.and_then(|ran| self.good(other, &taken, ran)) else {
                other.went().failed = 0;
                continue;
            };
            if taken.stop.load(Ordering::Relaxed) {
                // This machine was faster, and nobody needs it any more.
                continue;
            }
            self.desk.failed(taken.id);
            // Reports travel, and call a machine by its name.
            let (why, name) =
                (format!("{why:#}").replace(&other.host.address, &other.machine.name), &other.machine.name);
            self.tally().back.push(format!("{} came back from {name}: {why}", taken.wanted.name()));
            let mut went = other.went();
            went.failed += 1;
            if went.failed == TIMES {
                went.share.gone =
                    Some(format!("{TIMES} libraries came back one after another, the last one because {why}"));
            }
        }
    }

    /// Looks at what came back, and gives it to whoever waits for it.
    fn good(&self, other: &Other, taken: &Taken, ran: Ran) -> Result<()> {
        let wanted = &taken.wanted;
        if ran.code != 0 || ran.late {
            let said = ran.text("said")?;
            bail!("{}", if ran.late { "its time was over".to_owned() } else { first_error(&said) });
        }
        if !silent(&ran.text("said")?) {
            bail!("the compiler has something to say of its code");
        }
        let file = format!("lib{}.rlib", wanted.library.file);
        let theirs = std::fs::read(ran.path(&file)).with_context(|| file.clone())?;
        let has = |what: &[u8]| memmem::find(&theirs, what).is_some();
        let place = ran.text("place")?;
        if place.trim_end().len() < 5 || has(place.trim_end().as_bytes()) {
            bail!("it has a path of that machine inside");
        }
        if !self.check && !self.desk.wait_for_metadata(taken.id) {
            return Ok(());
        }
        if !has(&std::fs::read(wanted.made("rmeta"))?) {
            bail!("its metadata is not the same");
        }
        let machine = other.machine.name.clone();
        if self.check {
            self.did(wanted, &machine, theirs == std::fs::read(wanted.made("rlib"))?);
        } else {
            self.desk.made(taken.id, Theirs { machine, file, ran });
        }
        Ok(())
    }
}

/// What a compiler says to a person.
#[derive(Debug, Deserialize)]
struct Diagnostic {
    message: String,
    level: String,
}

/// The first thing that a compiler says is wrong.
fn first_error(said: &str) -> String {
    let mut all = said.lines().filter_map(|line| serde_json::from_str::<Diagnostic>(line).ok());
    let first = all.find(|one| one.level.starts_with("error")).map(|one| one.message);
    end_of(&first.unwrap_or_else(|| said.to_owned()), 3)
}

/// Whether a compiler says nothing after its metadata, besides that the code is there. If it does, Cargo has to hear it
/// from the one of here.
fn silent(said: &str) -> bool {
    let mut after = said.lines().map(written).skip_while(|written| written.as_deref() != Some("metadata"));
    after.next().is_some() && after.all(|written| written.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    const METADATA: &str = r#"{"$message_type":"artifact","artifact":"/r/out/libone-1.rmeta","emit":"metadata"}"#;
    const CODE: &str = r#"{"$message_type":"artifact","artifact":"/r/out/libone-1.rlib","emit":"link"}"#;
    const WARNING: &str = r#"{"$message_type":"diagnostic","message":"look","level":"warning","spans":[]}"#;
    const ERROR: &str = r#"{"$message_type":"diagnostic","message":"no `x` here","level":"error","spans":[]}"#;

    #[test]
    fn a_word_after_the_metadata_is_not_lost() {
        assert!(silent(&[WARNING, METADATA, CODE].join("\n")));
        for said in [&[METADATA, WARNING, CODE][..], &[METADATA, CODE, "note: more"], &[CODE], &[]] {
            assert!(!silent(&said.join("\n")), "{said:?}");
        }
    }

    #[test]
    fn it_says_what_was_wrong() {
        assert_eq!(first_error(&[WARNING, ERROR, METADATA].join("\n")), "no `x` here");
        assert_eq!(first_error("sh: one\nsh: two"), "sh: one\nsh: two");
    }
}
