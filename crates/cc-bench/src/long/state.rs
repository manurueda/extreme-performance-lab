//! What a long session has done until now, on the disk after each step, so that another process of ours can go on.

use anyhow::{Context, Result};
use cc_prompt::recall::Key;
use lab_core::environment::Environment;
use lab_core::event::Usage;
use lab_core::experiment::Experiment;
use lab_core::lab::Lab;
use lab_core::run::Outcome;
use lab_core::{ExperimentId, TaskId, jsonl};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Where it is, in the folder of the run.
pub const STATE: &str = "long.json";
/// A line for each piece that ended.
pub const PIECES: &str = "pieces.jsonl";
/// A line for each time that somebody asked for the facts.
pub const RECALLS: &str = "recalls.jsonl";
const VERSION: u32 = 1;

/// What a session has done until now.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct State {
    /// The version of this file.
    pub v: u32,
    /// The arm.
    pub arm: String,
    /// The place in the order.
    pub order: u32,
    /// The folder of ours where Claude Code works. It is outside of the lab, because the hidden checks are in there.
    pub place: PathBuf,
    /// The session of Claude Code.
    pub session: String,
    /// Whether some process was started with that session, and so it may be there. Only Claude Code knows whether it is.
    pub begun: bool,
    /// Whether it had a whole turn, and so there is something to lose.
    #[serde(default)]
    pub kept: bool,
    /// Whether the facts have been said.
    pub introduced: bool,
    /// For how long it has run, without the time in which the lab was stopped.
    pub ran_ms: f64,
    /// How many processes there have been.
    pub processes: u32,
    /// The processor time of those that have ended, with all that they had started.
    #[serde(default)]
    pub cpu_ms: f64,
    /// Of how many processes that is. The others ended without anybody looking.
    #[serde(default)]
    pub cpu_of: u32,
    /// How many of the cuts of the experiment have been.
    pub cuts: usize,
    /// How many times the lab itself was stopped.
    pub stops: u32,
    /// How many times Claude Code did not find its session again.
    pub lost: u32,
    /// How many pieces have begun.
    pub pieces: u32,
    /// The piece that it is doing.
    pub current: Option<Current>,
    /// What each conversation last said that it had used, by its session.
    pub said: BTreeMap<String, Used>,
    /// What asking for the facts cost.
    pub aside_usd: f64,
    /// The facts.
    pub key: Option<Key>,
    /// The fingerprint of each task.
    pub tasks: BTreeMap<TaskId, String>,
    /// Where it began.
    pub environment: Environment,
}

/// The piece that is being done.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Current {
    /// Which one, from 1.
    pub number: u32,
    /// The task.
    pub task: TaskId,
    /// What was in the places of the hidden files.
    pub before: BTreeMap<PathBuf, Option<String>>,
    /// Its repositories, and the commit where each begins.
    pub repositories: BTreeMap<PathBuf, String>,
    /// When it began, as the session counts the time.
    pub from_ms: f64,
    /// From when somebody wanted it to be said, with the start of a process if there had to be one, until its first
    /// request left.
    #[serde(default)]
    pub first_request_ms: Option<f64>,
    /// How long it has taken in the processes before this one.
    pub spent_ms: f64,
    /// How many times it was cut.
    pub cuts: u32,
    /// Whether some process has been told of it.
    #[serde(default)]
    pub announced: bool,
    /// All that the session had used when it began.
    pub used: Used,
    /// How many summaries, requests there had been in it, before the last cut.
    pub compactions: u32,
    /// Requests of the main agent.
    pub requests: u32,
}

/// Tokens and money.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Used {
    /// The tokens.
    pub usage: Usage,
    /// The money, as Claude Code estimates it.
    pub cost_usd: f64,
}

impl Used {
    /// Both together.
    pub fn plus(self, other: Self) -> Self {
        Self { usage: [self.usage, other.usage].into_iter().sum(), cost_usd: self.cost_usd + other.cost_usd }
    }

    /// What this has more than what there was before.
    pub fn since(self, before: Self) -> Self {
        let less = |now: u64, then: u64| now.saturating_sub(then);
        let (now, then) = (self.usage, before.usage);
        Self {
            usage: Usage {
                input: less(now.input, then.input),
                output: less(now.output, then.output),
                cache_read: less(now.cache_read, then.cache_read),
                cache_write: less(now.cache_write, then.cache_write),
            },
            cost_usd: (self.cost_usd - before.cost_usd).max(0.0),
        }
    }
}

/// A piece that ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    /// Which one, from 1.
    pub number: u32,
    /// The task.
    pub task: TaskId,
    /// How it ended.
    pub outcome: Outcome,
    /// When it began, in the time of the session.
    pub from_ms: f64,
    /// From when Claude Code got it until every check had passed. Only if it was accepted.
    pub tvc_ms: Option<f64>,
    /// How many times it was cut in the middle.
    pub cuts: u32,
    /// In which process of Claude Code it ended.
    pub process: u32,
    /// What it used.
    pub used: Used,
    /// Requests of the main agent.
    pub requests: u32,
    /// How many times the conversation was summarised.
    pub compactions: u32,
    /// How many tokens were in front of the model in its last request.
    pub context_tokens: Option<u64>,
    /// The memory of Claude Code with what it keeps running, once it had delivered.
    pub rss_bytes: Option<u64>,
    /// From when somebody wanted it to be said, with the start of a process if there had to be one, until its first
    /// request left. Nothing if it was cut before.
    #[serde(default)]
    pub first_request_ms: Option<f64>,
}

/// What came back of the facts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recalled {
    /// When, in the time of the session.
    pub at_ms: f64,
    /// After how many pieces.
    pub pieces: u32,
    /// How many of them came back right, from 0 to 1. Nothing if nobody answered.
    pub right: Option<f64>,
}

impl State {
    /// The one that a run has.
    pub fn read(folder: &Path) -> Result<Self> {
        let path = folder.join(STATE);
        let text = std::fs::read(&path).with_context(|| format!("{} cannot be read", path.display()))?;
        let state: Self = serde_json::from_slice(&text).with_context(|| path.display().to_string())?;
        anyhow::ensure!(state.v <= VERSION, "{} is of a newer program", path.display());
        Ok(state)
    }

    /// Writes it, whole or not at all.
    pub fn write(&self, folder: &Path) -> Result<()> {
        Ok(jsonl::replace(&folder.join(STATE), &serde_json::to_vec_pretty(self)?)?)
    }

    /// The version that we write.
    pub fn version() -> u32 {
        VERSION
    }

    /// All that every conversation has used.
    pub fn used(&self) -> Used {
        self.said.values().copied().fold(Used::default(), Used::plus)
    }
}

/// The pieces that ended, in order and each one once: whoever was stopped right after writing one can write it again.
pub fn pieces(folder: &Path) -> Vec<Piece> {
    let all = jsonl::read_all::<Piece>(&folder.join(PIECES)).map(|(all, _)| all).unwrap_or_default();
    let by_number: BTreeMap<u32, Piece> = all.into_iter().map(|piece| (piece.number, piece)).collect();
    by_number.into_values().collect()
}

/// What came back of the facts, each time.
pub fn recalls(folder: &Path) -> Vec<Recalled> {
    jsonl::read_all(&folder.join(RECALLS)).map(|(all, _)| all).unwrap_or_default()
}

/// The sessions of an experiment that somebody stopped before their end, with their folders.
pub fn unfinished(lab: &Lab, experiment: &ExperimentId) -> Result<Vec<(PathBuf, State)>> {
    let Ok(entries) = std::fs::read_dir(lab.runs()) else { return Ok(Vec::new()) };
    let mut found = Vec::new();
    for entry in entries {
        let folder = entry?.path();
        if folder.join("run.json").exists() || !folder.join(STATE).is_file() {
            continue;
        }
        let text = std::fs::read(folder.join(crate::record::EXPERIMENT))?;
        let of: Experiment = serde_json::from_slice(&text).with_context(|| folder.display().to_string())?;
        if of.id == *experiment {
            found.push((folder.clone(), State::read(&folder)?));
        }
    }
    found.sort_by_key(|(_, state)| state.order);
    Ok(found)
}
