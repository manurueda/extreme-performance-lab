//! The tools that Claude Code itself has. No file says them, and we never start it to ask: the first event of a session
//! lists them, so they are in the records of the lab, if it has any.

use crate::clean;
use jiff::Timestamp;
use lab_core::Observed;
use lab_core::event::{Body, Event};
use lab_core::experiment::{Claude, Experiment};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

/// How many runs we look at, from the last one.
const MOST_RUNS: usize = 2000;
/// How much of the events of each one: a session says it at its beginning.
const MOST_BYTES: u64 = 4 << 20;
/// A copy of an experiment that is larger than this is not read.
const MOST_EXPERIMENT: u64 = 1 << 20;
/// How to know them.
const HOW: &str = "a session with `cc-profiler run`, or an experiment of `cc-bench`, writes them down";

/// The tools that a session had without those of MCP.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeTools {
    /// Their names, in order. Settings that deny a whole tool take it from here too.
    pub names: Vec<String>,
    /// The version of Claude Code that had them.
    pub claude_version: Option<String>,
    /// When that session began.
    pub when: Timestamp,
    /// The run of the lab that has the record.
    pub run: String,
}

/// Why nobody knows them, when nobody looked.
pub(crate) fn nobody_looked() -> Observed<NativeTools> {
    Observed::unknown(format!("nobody looked in the records of a lab: {HOW}"))
}

/// Those of the last run in this folder that says them, without the runs that were given only some.
pub fn last_seen(runs: &Path) -> Observed<NativeTools> {
    let folders = std::fs::read_dir(runs).into_iter().flatten().flatten();
    // Their names begin with their date.
    let mut names: Vec<String> = folders.filter_map(|one| one.file_name().into_string().ok()).collect();
    names.retain(|name| name.starts_with("r-"));
    names.sort_unstable_by(|one, other| other.cmp(one));
    let found = names.iter().take(MOST_RUNS).find_map(|name| seen(&runs.join(name), name));
    Observed::from_option(found, format!("no record of this lab has them: {HOW}"))
}

fn seen(folder: &Path, run: &str) -> Option<NativeTools> {
    let events = File::open(folder.join("events.jsonl")).ok()?;
    let mut arm = None;
    let started = BufReader::new(events.take(MOST_BYTES)).split(b'\n').map_while(Result::ok).find_map(|line| {
        let event: Event = serde_json::from_slice(&line).ok()?;
        match event.body {
            Body::RunStarted(run) => {
                arm = run.arm;
                None
            }
            Body::SessionStarted(session) if !session.tool_names.is_empty() => Some((event.at.utc, session)),
            _ => None,
        }
    });
    let (when, session) = started?;
    if only_some(&folder.join("experiment.json"), arm.as_deref()) {
        return None;
    }
    let native = session.tool_names.iter().filter(|name| !name.starts_with("mcp__"));
    let mut names: Vec<String> = native.map(|name| clean::text(name)).collect();
    names.sort_unstable();
    names.dedup();
    let claude_version = session.claude_version.as_deref().map(clean::text);
    (!names.is_empty()).then(|| NativeTools { names, claude_version, when, run: clean::text(run) })
}

/// Whether the experiment gave that arm only some of the tools. If nobody can tell, it says yes.
fn only_some(copy: &Path, arm: Option<&str>) -> bool {
    let file = match File::open(copy) {
        Ok(file) => file,
        // A run that is of no experiment.
        Err(problem) => return problem.kind() != std::io::ErrorKind::NotFound,
    };
    let Ok(experiment) = serde_json::from_reader::<_, Experiment>(BufReader::new(file.take(MOST_EXPERIMENT))) else {
        return true;
    };
    let levels = experiment.factors.iter().flat_map(|factor| &factor.levels);
    let mine: Vec<_> = experiment.arms.iter().filter(|one| Some(one.name.as_str()) == arm).collect();
    // An arm that is made of several levels has a name of its own, and then any of them counts.
    let arms = if mine.is_empty() { experiment.arms.iter().chain(levels).collect() } else { mine };
    let base = experiment.workload.claude();
    base.into_iter().chain(arms.into_iter().map(|arm| &arm.claude)).any(limits)
}

fn limits(claude: &Claude) -> bool {
    const FLAGS: [&str; 5] = ["--tools", "--bare", "--disallowedTools", "--disallowed-tools", "--safe-mode"];
    let flag = |argument: &String| FLAGS.contains(&argument.split('=').next().unwrap_or_default());
    let denied = claude.settings.as_ref().and_then(|settings| settings.pointer("/permissions/deny"));
    claude.tools.is_some() || claude.arguments.iter().any(flag) || denied.is_some()
}
