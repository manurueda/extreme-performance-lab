//! Whether it is worth it: what the way there and back costs, against what the other machine saves.

use crate::hosts::Host;
use crate::run::{Job, Ready, Times};
use crate::ssh::Ssh;
use anyhow::{Context, Result, bail};
use cc_cache::process::{self, Limits, Watch};
use lab_core::Observed;
use serde::Serialize;
use std::process::Command;

/// Less than this says nothing of how fast a network is.
const ENOUGH: u64 = 256 << 10;

/// What came out.
#[derive(Debug, Clone, Serialize)]
pub struct Comparison {
    /// What the command took here, each time.
    pub here_ms: Vec<f64>,
    /// Where the time went there, each time.
    pub there: Vec<Times>,
    /// What the numbers say.
    pub verdict: Verdict,
}

/// What the numbers say. Everything is of medians, and what is worked out from them says how.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Verdict {
    /// How much less it takes with the other machine. Less than nothing: it takes longer.
    pub saved_ms: f64,
    /// What it costs to go there, without sending any content and without the command.
    pub fixed_ms: f64,
    /// From how long a command like this one is worth it, if there is nothing to send.
    pub worth_from_ms: Observed<f64>,
    /// How much content can be sent and still save time with this command.
    pub worth_up_to_bytes: Observed<f64>,
}

/// The one in the middle.
fn median(mut all: Vec<f64>) -> f64 {
    all.sort_by(f64::total_cmp);
    match all.len() {
        0 => f64::NAN,
        many if many % 2 == 1 => all[many / 2],
        many => (all[many / 2 - 1] + all[many / 2]) / 2.0,
    }
}

/// What these times say.
pub fn verdict(here_ms: &[f64], there: &[Times]) -> Verdict {
    let of = |what: fn(&Times) -> f64| median(there.iter().map(what).collect());
    let here = median(here_ms.to_vec());
    let command = of(|times| times.command_ms);
    let fixed = of(|times| times.total_ms - times.command_ms - times.send_ms);
    let method = "a longer command would be as much faster there as this one";
    let worth_from_ms = if command < here {
        Observed::estimated(fixed / (1.0 - command / here), method)
    } else {
        Observed::unknown("the command is not faster there, so no length is enough")
    };
    let sent: Vec<_> = there.iter().filter(|times| times.sent_bytes >= ENOUGH && times.send_ms > 0.0).collect();
    let worth_up_to_bytes = if sent.is_empty() {
        Observed::unknown("too little was sent to know how fast the network is: `probe` measures it")
    } else {
        let rate = median(sent.iter().map(|times| times.sent_bytes as f64 / times.send_ms).collect());
        let left = (here - command - fixed).max(0.0);
        Observed::estimated((left * rate).floor(), "what is left of the time saved, at the speed of what was sent")
    };
    Verdict { saved_ms: here - of(|times| times.total_ms), fixed_ms: fixed, worth_from_ms, worth_up_to_bytes }
}

/// Runs a job here and there, one after the other, this many times. What it makes goes nowhere.
pub fn compare(job: &Job, ssh: &Ssh, host: &Host, samples: u32) -> Result<Comparison> {
    let ready = job.ready()?;
    let (mut here_ms, mut there) = (Vec::new(), Vec::new());
    for sample in 0..samples {
        // Who goes first changes, so that what changes slowly is not always of the same one.
        for turn in [sample % 2, 1 - sample % 2] {
            if turn == 0 {
                here_ms.push(here(job, &ready)?);
                continue;
            }
            let place = tempfile::tempdir()?;
            let answer = job.send(ssh, host, &ready, place.path(), None)?;
            if answer.code != 0 || answer.late {
                bail!("the command ended with {} there, and a failure is not a time", answer.code);
            }
            there.push(answer.times);
        }
    }
    let verdict = verdict(&here_ms, &there);
    Ok(Comparison { here_ms, there, verdict })
}

/// What the command takes here, in a folder of its own with the same files and the same clean environment.
fn here(job: &Job, ready: &Ready) -> Result<f64> {
    let place = tempfile::tempdir()?;
    let work = place.path().join("work");
    for folder in ["work", "home", "tmp"] {
        std::fs::create_dir(place.path().join(folder))?;
    }
    for file in &ready.files {
        let to = work.join(&file.path);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(ready.folder.join(&file.path), &to).with_context(|| file.path.clone())?;
    }
    let mut command = Command::new("/usr/bin/env");
    command.args(&job.command).current_dir(&work).env_clear().env("LANG", "C.UTF-8");
    command.env("PATH", std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into()));
    command.env("HOME", place.path().join("home")).env("TMPDIR", place.path().join("tmp")).envs(&ready.env);
    let mut watch = Watch { stdout: &mut std::io::sink(), stderr: &mut std::io::sink() };
    let ended = process::run(&mut command, Limits { time: Some(job.time), said: 4096 }, &mut watch)?;
    if ended.code() != 0 {
        let said = String::from_utf8_lossy(&ended.stderr.bytes).into_owned();
        bail!("the command ended with {} here, and a failure is not a time: {}", ended.code(), said.trim());
    }
    Ok(ended.took.as_secs_f64() * 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn times(command_ms: f64, send_ms: f64, sent_bytes: u64) -> Times {
        Times { command_ms, send_ms, sent_bytes, total_ms: command_ms + send_ms + 100.0, ..Default::default() }
    }

    #[test]
    fn it_says_from_which_size_it_is_worth_it() {
        // Twice as fast there, 100 ms of way, and a megabyte in 10 ms.
        let said = verdict(&[1000.0, 1000.0, 4000.0], &[times(500.0, 10.0, 1_000_000), times(500.0, 0.0, 2000)]);
        assert_eq!(said.fixed_ms, 100.0);
        assert_eq!(said.saved_ms, 1000.0 - 605.0);
        assert_eq!(said.worth_from_ms.value(), Some(&200.0));
        assert_eq!(said.worth_up_to_bytes.value(), Some(&40_000_000.0));
    }

    #[test]
    fn a_slower_machine_is_never_worth_it() {
        let said = verdict(&[100.0], &[times(150.0, 0.0, 2000)]);
        assert!(said.saved_ms < 0.0);
        assert!(said.worth_from_ms.value().is_none() && said.worth_up_to_bytes.value().is_none());
        let slow = verdict(&[100.0], &[times(90.0, 1000.0, 1_000_000)]);
        assert_eq!(slow.worth_up_to_bytes.value(), Some(&0.0));
        assert_eq!(slow.worth_from_ms.value().map(|time| time.round()), Some(1000.0));
    }
}
