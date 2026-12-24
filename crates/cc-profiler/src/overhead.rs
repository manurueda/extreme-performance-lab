//! What measuring costs: the same command with and without each of our sources.

use crate::launch::{Input, Launch, Output, launch};
use crate::recorder::Recorder;
use lab_core::measure::{Measure, Unit};
use lab_core::{Clock, RunId, SystemClock};
use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// What is on in each arm. The first one has nothing, and is what the others are compared with.
const ARMS: [(&str, bool, bool); 4] =
    [("none", false, false), ("telemetry", true, false), ("samples", false, true), ("all", true, true)];

/// Runs the command so many times in each arm. In each round every arm runs once, and each round begins with another one,
/// so that a machine that gets slower meanwhile makes all of them slower. One round more goes first and does not count.
pub async fn measure(
    command: &[OsString],
    rounds: u32,
    folder: &Path,
    limit: Duration,
) -> anyhow::Result<Vec<Measure>> {
    let (program, arguments) = command.split_first().ok_or_else(|| anyhow::anyhow!("which command?"))?;
    // Whoever reads the stream sees every byte before whoever asked, so it counts too.
    let stream = is_stream(arguments);
    let mut measures = ARMS.map(|(name, ..)| Measure::new("profiler.overhead").label("sources", name));
    let recorder = Arc::new(Recorder::open(folder.join("events.jsonl"), Some(RunId::fresh()), None)?);
    for round in 0..=rounds as usize {
        for turn in 0..ARMS.len() {
            let at = (round + turn) % ARMS.len();
            let (name, telemetry, samples) = ARMS[at];
            let mut what = Launch::new(program, arguments);
            what.input = Input::Nothing;
            what.stdout = Output::Nowhere;
            what.stderr = Output::Nowhere;
            what.own_group = true;
            what.limit = Some(limit);
            what.telemetry = telemetry;
            what.stream = stream && name == "all";
            if !samples {
                what.look_at_program = None;
                what.look_at_machine = None;
            }
            let finished = launch(what, recorder.clone(), std::future::pending()).await?;
            if round == 0 {
                continue;
            }
            match (finished.stopped, finished.code()) {
                (Some(_), _) => measures[at].failed("timed out"),
                (None, 0) => {
                    let wall = finished.ended.since(finished.started).as_secs_f64() * 1000.0;
                    measures[at].sample("wall_ms", Unit::Ms, wall);
                }
                (None, code) => measures[at].failed(format!("ended with {code}")),
            }
        }
    }
    Ok(measures.into())
}

/// Whether these arguments ask Claude Code for its stream of JSON.
pub fn is_stream(arguments: &[OsString]) -> bool {
    arguments.iter().any(|one| one == "stream-json" || one == "--output-format=stream-json")
}

/// What one start of our hook costs to whoever waits for it.
pub fn hook(program: &Path, rounds: u32, folder: &Path) -> anyhow::Result<Measure> {
    use std::io::Write as _;
    let input = serde_json::json!({
        "session_id": "probe", "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_use_id": "toolu_probe",
        "tool_input": { "command": "x".repeat(2000) },
    })
    .to_string();
    let mut measure = Measure::new("profiler.hook");
    for round in 0..=rounds {
        let started = SystemClock.now();
        let mut child = std::process::Command::new(program)
            .args(["hook", "--events"])
            .arg(folder.join("hook.jsonl"))
            .env(crate::setup::KEY, folder.join("key"))
            .stdin(std::process::Stdio::piped())
            .spawn()?;
        // The pipe closes here, and that is the end of the input.
        let written = child.stdin.take().map_or(Ok(()), |mut stdin| stdin.write_all(input.as_bytes()));
        let status = child.wait()?;
        written?;
        let wall = SystemClock.now().since(started).as_secs_f64() * 1000.0;
        match (round, status.success()) {
            (0, _) => {}
            (_, true) => measure.sample("wall_ms", Unit::Ms, wall),
            (_, false) => measure.failed(status.to_string()),
        }
    }
    Ok(measure)
}
