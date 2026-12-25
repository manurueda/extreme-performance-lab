//! Invented numbers, to see what an answer looks like before anybody measures.
//!
//! They are the examples with which this lab was designed: a task of 142.8 seconds taken apart, and an experiment
//! where 31 minutes become 12 minutes and 40 seconds. Nobody measured any of it. Their runs are of the dataset `demo`,
//! their names begin with `demo-`, and whatever shows them says that they are invented.

use anyhow::{Context, Result, bail};
use lab_core::clock::Stamp;
use lab_core::environment::{ClaudeSetup, Environment};
use lab_core::event::{
    Body, ChunkOf, Event, HostSample, Pressure, RequestFinished, RunStarted, SessionFinished, SessionStarted, Source,
    Thermal, Usage,
};
use lab_core::experiment::Experiment;
use lab_core::jsonl::Writer;
use lab_core::lab::Lab;
use lab_core::run::{self, Cache, Dataset, Outcome, RunRecord};
use lab_core::{AgentId, ExperimentId, Observed, RequestId, RunId, SessionId, TaskId, ToolCallId};
use lab_stats::Rng;
use lab_trace::Trace;
use std::collections::BTreeMap;
use std::time::Duration;

/// The name of the experiment that nobody ran.
pub const EXPERIMENT: &str = "EXP-DEMO";

/// How the names of all its runs begin.
pub const PREFIX: &str = "demo-";

const DEFINITION: &str = r#"
id = "EXP-DEMO"
title = "An invented example: 31 minutes against 12 minutes and 40 seconds"
line = "observability"
hypothesis = "Nothing: these numbers are invented, to show what an answer looks like"
impact = "low"
owner = "nobody"
rollback = "cc-report demo --remove --yes"
metrics = { primary = "tvc_ms", secondary = ["agents_peak", "tps_task"] }

[workload]
kind = "claude"
tasks = ["DEMO-01"]
claude = { model = "invented-model", effort = "medium" }

[[arm]]
name = "baseline"
role = "baseline"

[[arm]]
name = "candidate"
"#;

/// The experiment of the demo. It is in no folder: nobody can take it for one of the lab.
pub fn experiment() -> Option<Experiment> {
    toml_of(DEFINITION)
}

fn toml_of(text: &str) -> Option<Experiment> {
    toml::from_str(text).ok()
}

/// Where the time goes in the example of 142.8 seconds, in milliseconds. A real run cannot tell the network from the
/// wait for the provider, or the terminal from Claude Code itself: here somebody made them up.
pub const BREAKDOWN: [(&str, f64); 8] = [
    ("phase_generation_ms", 71_200.0),
    ("phase_build_ms", 29_400.0),
    ("phase_waiting_ms", 18_200.0),
    ("phase_tools_ms", 12_100.0),
    ("phase_network_ms", 6_400.0),
    ("phase_hooks_ms", 3_100.0),
    ("phase_runtime_ms", 1_900.0),
    ("phase_terminal_ms", 500.0),
];

const BASELINE_MS: f64 = 1_860_000.0;
const CANDIDATE_MS: f64 = 760_000.0;
const HORIZON_MS: f64 = 3_600_000.0;
/// How far from the middle each run is. The middle one of the accepted ones is exactly the example.
const BASELINE: [Option<f64>; 10] = [
    Some(30_000.0),
    Some(-130_000.0),
    Some(0.0),
    Some(75_000.0),
    Some(-210_000.0),
    None,
    Some(130_000.0),
    Some(-30_000.0),
    Some(210_000.0),
    Some(-75_000.0),
];
const CANDIDATE: [f64; 10] =
    [-12_000.0, 62_000.0, 4_000.0, -41_000.0, 27_000.0, -4_000.0, 12_000.0, -62_000.0, 41_000.0, -27_000.0];

/// A run with its events, if it has any.
#[derive(Debug, Clone)]
pub struct Invented {
    /// Its record.
    pub record: RunRecord,
    /// Its events.
    pub events: Vec<Event>,
}

/// Every run of the demo, always the same.
pub fn runs() -> Vec<Invented> {
    let mut all = vec![breakdown()];
    let mut order = 0;
    for block in 0..BASELINE.len() {
        // The order changes from block to block, as in an experiment.
        let mut arms = ["baseline", "candidate"];
        if block % 2 == 1 {
            arms.reverse();
        }
        for arm in arms {
            let tvc = match arm {
                "baseline" => BASELINE[block].map(|more| BASELINE_MS + more),
                _ => Some(CANDIDATE_MS + CANDIDATE[block]),
            };
            // One of each arm has a timeline.
            all.push(one(arm, block as u32, order, tvc, block == 2));
            order += 1;
        }
    }
    all
}

/// A moment of the demo: so many milliseconds after it begins.
fn moment(ms: f64) -> Stamp {
    use lab_core::clock::{Clock, ManualClock};
    ManualClock::new().now().plus(Duration::from_secs_f64(ms.max(0.0) / 1000.0))
}

fn environment() -> Environment {
    Environment {
        lab: env!("CARGO_PKG_VERSION").to_owned(),
        os: Some("an invented system".into()),
        site: Some("nowhere".into()),
        claude: Some(ClaudeSetup {
            version: Some("0.0.0-invented".into()),
            model: Some("invented-model".into()),
            effort: Some("medium".into()),
            mode: Some("headless".into()),
            ..ClaudeSetup::default()
        }),
        ..Environment::default()
    }
}

fn one(arm: &str, block: u32, order: u32, tvc: Option<f64>, with_events: bool) -> Invented {
    let candidate = arm == "candidate";
    let run_id = RunId::new(format!("{PREFIX}{arm}-{:02}", block + 1));
    // An hour for each run, so that none is over another one.
    let begins = f64::from(order + 1) * 3_600_000.0;
    let mut rng = Rng::part(48, u64::from(order));
    let mut near = |value: f64, spread: f64| value * (1.0 + spread * (2.0 * rng.unit() - 1.0));

    let (agents, tps) = if candidate { (48.0, 2840.0) } else { (6.0, 610.0) };
    let took = tvc.unwrap_or(HORIZON_MS);
    let output = tps * took / 1000.0;
    let usage = Usage {
        input: near(output * 0.4, 0.1) as u64,
        output: output.round() as u64,
        cache_read: near(output * 9.0, 0.1) as u64,
        cache_write: near(output * 0.8, 0.1) as u64,
    };
    let events = match (with_events, tvc) {
        (true, Some(tvc)) => many_agents(&run_id, arm, block, begins, tvc, agents as usize, usage),
        _ => Vec::new(),
    };
    let mut metrics = BTreeMap::new();
    if !events.is_empty() {
        let known = Trace::of(&events).metrics.into_iter().filter(|(_, value)| value.value().is_some());
        metrics.extend(known);
    }
    // The record says these as fields.
    for name in ["tvc_ms", "first_delivery_ms", "validation_ms", "cost_usd"] {
        metrics.remove(name);
    }
    // The page has it for each agent too, and both have to say the same.
    let writing = metrics.remove("tps_active");
    for (name, value) in [
        ("agents", agents),
        ("agents_peak", agents),
        ("tps_task", tps),
        ("tps_active", near(112.0, 0.06)),
        ("ttft_ms_p50", near(1_400.0, 0.1)),
        ("ttft_ms_p95", near(3_900.0, 0.1)),
        ("cache_share", usage.cache_share().unwrap_or(0.0)),
        ("requests", (output / 1_300.0).round()),
        ("requests_failed", if tvc.is_none() { 3.0 } else { 0.0 }),
        ("throttled", if candidate { f64::from(block % 4) } else { 0.0 }),
        ("cpu_ratio", near(if candidate { 0.74 } else { 0.38 }, 0.08).min(1.0)),
        ("gpu_ratio", near(0.05, 0.3)),
        ("memory_used_bytes", near(if candidate { 41.0 } else { 23.0 }, 0.05) * 1_073_741_824.0),
        ("swap_used_bytes", 0.0),
        ("queue_ms", near(if candidate { 38_000.0 } else { 9_000.0 }, 0.2)),
    ] {
        metrics.insert(name.to_owned(), Observed::Known(value));
    }
    metrics.extend(writing.map(|writing| ("tps_active".to_owned(), writing)));
    // Many agents leave the machine short of memory in some of their runs, and hot in more of them.
    let (short, hot) = (candidate && block % 3 == 2, candidate && block % 3 != 1);
    let level = |over: bool| f64::from(u8::from(over));
    for (name, value) in [
        ("memory_pressure_worst", level(short)),
        ("memory_pressure_ratio", 0.21 * level(short)),
        ("thermal_worst", level(hot)),
        ("thermal_ratio", 0.55 * level(hot)),
        ("temperature_c", if hot { 84.0 } else { 64.0 } + f64::from(block)),
    ] {
        // Those that have events say it themselves.
        metrics.entry(name.to_owned()).or_insert(Observed::Known(value));
    }
    let record = RunRecord {
        v: run::VERSION,
        run_id,
        dataset: Dataset::Demo,
        experiment: Some(ExperimentId::from(EXPERIMENT)),
        arm: arm.to_owned(),
        task: Some(TaskId::from("DEMO-01")),
        split: None,
        block,
        repetition: block,
        order,
        cache: Cache::Warm,
        copies: 1,
        started: moment(begins),
        environment: environment(),
        outcome: if tvc.is_some() { Outcome::Accepted } else { Outcome::TimedOut },
        horizon_ms: HORIZON_MS,
        tvc_ms: tvc,
        first_delivery_ms: tvc.map(|tvc| tvc - 24_000.0),
        validation_ms: tvc.map(|_| 22_000.0),
        usage: Observed::Known(usage),
        cost_usd: Observed::Known(near(if candidate { 8.9 } else { 9.6 }, 0.05)),
        metrics,
        problems: Vec::new(),
        critical: Vec::new(),
        rules: BTreeMap::new(),
        files: BTreeMap::new(),
        gone: BTreeMap::new(),
    };
    Invented { record, events }
}

/// Writes down what a run does, one thing after another.
struct Script {
    events: Vec<Event>,
    run: RunId,
    /// When the run begins, in milliseconds of the demo.
    begins: f64,
    /// How many requests, tools and builds there were, for their names.
    names: u32,
}

impl Script {
    fn say(&mut self, at: f64, agent: Option<&AgentId>, source: Source, body: Body) -> &mut Event {
        let mut event = Event::new(moment(self.begins + at), source, body);
        event.run_id = Some(self.run.clone());
        event.session_id = Some(SessionId::from("demo"));
        event.agent_id = agent.cloned();
        self.events.push(event);
        let last = self.events.len() - 1;
        &mut self.events[last]
    }

    fn name(&mut self) -> u32 {
        self.names += 1;
        self.names
    }

    /// A request: it waits, and then the model writes.
    fn request(&mut self, at: f64, agent: Option<&AgentId>, waits: f64, writes: f64, usage: Usage) -> f64 {
        let id = RequestId::new(format!("demo-request-{}", self.name()));
        let model = || Some("invented-model".to_owned());
        self.say(at, agent, Source::Cli, Body::RequestStarted { model: model() }).request_id = Some(id.clone());
        self.say(at + waits, agent, Source::Cli, Body::RequestFirstEvent).request_id = Some(id.clone());
        let end = at + waits + writes;
        for piece in 1..=4 {
            let chunk = Body::StreamChunk { of: ChunkOf::Text, bytes: usage.output };
            let when = at + waits + writes * f64::from(piece) / 4.0 - 1.0;
            self.say(when, agent, Source::Cli, chunk).request_id = Some(id.clone());
        }
        let asked = if agent.is_some() { "agent" } else { "main" };
        let finished = RequestFinished {
            model: model(),
            usage,
            ttft_ms: Some(waits),
            query_source: Some(asked.to_owned()),
            ..RequestFinished::default()
        };
        // The telemetry is what counts the tokens of each request.
        self.say(end, agent, Source::Otel, Body::RequestFinished(finished)).request_id = Some(id);
        end
    }

    fn tool(&mut self, at: f64, agent: Option<&AgentId>, tool: &str, takes: f64) -> f64 {
        let id = ToolCallId::new(format!("demo-tool-{}", self.name()));
        self.call(at, agent, tool, id, takes)
    }

    fn call(&mut self, at: f64, agent: Option<&AgentId>, tool: &str, id: ToolCallId, takes: f64) -> f64 {
        let started = Body::ToolStarted { tool: tool.to_owned(), mcp_server: None, input: None };
        self.say(at, agent, Source::Cli, started).tool_call_id = Some(id.clone());
        let finished = Body::ToolFinished {
            tool: tool.to_owned(),
            ok: Some(true),
            duration_ms: None,
            output: None,
            exit_code: None,
        };
        self.say(at + takes, agent, Source::Cli, finished).tool_call_id = Some(id);
        at + takes
    }

    /// A build inside of a use of the shell, after waiting for its turn.
    fn build(&mut self, at: f64, agent: Option<&AgentId>, queues: f64, takes: f64) -> f64 {
        let ticket = u64::from(self.name());
        let label = || "cargo build".to_owned();
        self.say(at, agent, Source::Resources, Body::BuildQueued { ticket, label: label() });
        let started = Body::BuildStarted { ticket, label: label(), cpus: 4, memory_bytes: 2 << 30 };
        self.say(at + queues, agent, Source::Resources, started);
        let end = at + queues + takes;
        let finished = Body::BuildFinished { ticket, label: label(), exit_code: Some(0) };
        self.say(end, agent, Source::Resources, finished);
        self.tool(at, agent, "Bash", queues + takes)
    }

    fn hook(&mut self, at: f64, hook: &str, takes: f64) -> f64 {
        let hook_event = hook.to_owned();
        self.say(at, None, Source::Hook, Body::HookStarted { hook_event: hook_event.clone(), name: None });
        let finished = Body::HookFinished {
            hook_event,
            name: None,
            duration_ms: Some(takes),
            ok: Some(true),
            blocked: Some(false),
        };
        self.say(at + takes, None, Source::Hook, finished);
        at + takes
    }

    fn begin(run: &RunId, begins: f64, started: RunStarted) -> Self {
        let mut script = Self { events: Vec::new(), run: run.clone(), begins, names: 0 };
        script.say(0.0, None, Source::Harness, Body::RunStarted(started));
        script.say(0.0, None, Source::Harness, Body::Note { text: "invented for the demo".into() });
        script.say(0.0, None, Source::Harness, Body::PromptSent);
        let session = SessionStarted {
            claude_version: Some("0.0.0-invented".into()),
            model: Some("invented-model".into()),
            ..SessionStarted::default()
        };
        script.say(0.0, None, Source::Cli, Body::SessionStarted(session));
        script
    }

    fn finish(mut self, delivered: f64, end: f64, usage: Usage) -> Vec<Event> {
        self.say(delivered, None, Source::Harness, Body::FirstDelivery);
        let session = SessionFinished { ok: Some(true), usage: Some(usage), ..SessionFinished::default() };
        self.say(delivered, None, Source::Cli, Body::SessionFinished(session));
        self.say(end, None, Source::Harness, Body::RunFinished { outcome: Outcome::Accepted });
        self.events.sort_by_key(|event| event.at.mono_ns);
        self.events
    }
}

/// A part of what a run wrote, with its share of the rest.
fn part(usage: Usage, share: f64) -> Usage {
    let of = |count: u64| (count as f64 * share) as u64;
    Usage {
        input: of(usage.input),
        output: of(usage.output),
        cache_read: of(usage.cache_read),
        cache_write: of(usage.cache_write),
    }
}

/// The task of 142.8 seconds.
fn breakdown() -> Invented {
    let run_id = RunId::new(format!("{PREFIX}breakdown"));
    let usage = Usage { input: 9_000, output: 5_340, cache_read: 210_000, cache_write: 16_000 };
    let started = RunStarted {
        experiment: None,
        arm: Some("example".into()),
        task: Some("DEMO-02".into()),
        block: None,
        boot: None,
    };
    let mut script = Script::begin(&run_id, 0.0, started);
    let mut at = 0.0;
    for round in 0..4 {
        // Claude Code and the terminal, the wait with the network inside, and the model.
        at += 600.0;
        at = script.request(at, None, 6_150.0, 17_800.0, part(usage, 0.25));
        at = match round {
            0 => {
                at = script.hook(at, "PreToolUse", 1_000.0);
                script.tool(at, None, "Read", 7_100.0)
            }
            1 => {
                at = script.build(at, None, 0.0, 14_700.0);
                script.hook(at, "PostToolUse", 1_100.0)
            }
            2 => {
                at = script.tool(at, None, "Edit", 5_000.0);
                script.build(at, None, 0.0, 14_700.0)
            }
            _ => script.hook(at, "Stop", 1_000.0),
        };
    }
    let events = script.finish(at, at, usage);
    let mut metrics: BTreeMap<String, Observed<f64>> =
        BREAKDOWN.iter().map(|(name, time)| ((*name).to_owned(), Observed::Known(*time))).collect();
    for (name, value) in Trace::of(&events).metrics {
        // Its own phases are the ones of the example, and the record has fields for the others.
        let has_a_field = ["tvc_ms", "first_delivery_ms", "validation_ms", "cost_usd"].contains(&name.as_str());
        if !name.starts_with("phase_") && !has_a_field {
            metrics.insert(name, value);
        }
    }
    let total = BREAKDOWN.iter().map(|(_, time)| time).sum();
    let record = RunRecord {
        v: run::VERSION,
        run_id,
        dataset: Dataset::Demo,
        experiment: None,
        arm: "example".into(),
        task: Some("DEMO-02".into()),
        started: moment(0.0),
        environment: environment(),
        tvc_ms: Some(total),
        first_delivery_ms: Some(total),
        usage: Observed::Known(usage),
        cost_usd: Observed::unknown("nobody made it up"),
        metrics,
        ..run::example("example", total)
    };
    Invented { record, events }
}

/// A run where the main agent launches others, waits for them, builds and is checked.
fn many_agents(run: &RunId, arm: &str, block: u32, begins: f64, tvc: f64, agents: usize, usage: Usage) -> Vec<Event> {
    let started = RunStarted {
        experiment: Some(EXPERIMENT.into()),
        arm: Some(arm.to_owned()),
        task: Some("DEMO-01".into()),
        block: Some(block),
        boot: None,
    };
    let mut script = Script::begin(run, begins, started);
    let mut rng = Rng::new(agents as u64);
    let mut from = |low: f64, high: f64| low + (high - low) * rng.unit();
    let delivered = tvc - 24_000.0;
    // All that is written, over some rounds of each agent and three of the main one.
    let rounds = 9;
    let share = 1.0 / (agents * rounds + 3) as f64;
    let mut at = script.request(500.0, None, 1_900.0, 14_000.0, part(usage, share));
    at = script.tool(at, None, "Read", 2_500.0);
    let launched = at;
    let together = delivered - 95_000.0;
    for number in 0..agents {
        let id = AgentId::new(format!("demo-{:02}", number + 1));
        let kind = ["Explore", "general-purpose", "Plan"][number % 3].to_owned();
        let begin = launched + number as f64 * 700.0;
        // The last one decides when the main one can go on.
        let end = if number == agents / 2 { together } else { together - from(6_000.0, 150_000.0) };
        let launch = ToolCallId::new(format!("launch-{id}"));
        script.call(begin, None, "Agent", launch.clone(), end - begin);
        let body = Body::AgentStarted { agent_type: Some(kind.clone()), background: Some(false) };
        script.say(begin, Some(&id), Source::Cli, body).tool_call_id = Some(launch);
        let each = (end - begin) / rounds as f64;
        for round in 0..rounds {
            let start = begin + round as f64 * each;
            let waits = from(900.0, 3_500.0);
            let works = each * from(0.18, 0.4);
            let writes = each - waits - works;
            let next = script.request(start, Some(&id), waits, writes, part(usage, share));
            // The last piece ends when the agent does, and not a hair later.
            let left = (start + each - next).max(1.0) - 0.5;
            match (number + round) % 5 {
                0 => script.build(next, Some(&id), left * 0.3, left * 0.7),
                1 | 3 => script.tool(next, Some(&id), "Read", left),
                2 => script.tool(next, Some(&id), "Edit", left),
                _ => script.tool(next, Some(&id), "mcp__demo__search", left),
            };
        }
        let body = Body::AgentFinished {
            agent_type: Some(kind),
            ok: Some(true),
            duration_ms: None,
            tool_uses: Some(rounds as u64),
            tokens: None,
        };
        script.say(end, Some(&id), Source::Cli, body);
    }
    at = script.request(together + 300.0, None, 2_400.0, 26_000.0, part(usage, share));
    at = script.build(at, None, 0.0, 41_000.0);
    script.request(at + 200.0, None, 1_600.0, delivered - at - 1_800.0, part(usage, share));
    let check = || "hidden tests".to_owned();
    script.say(delivered + 2_000.0, None, Source::Harness, Body::CheckStarted { check: check() });
    let passed = Body::CheckFinished { check: check(), passed: true, exit_code: Some(0) };
    script.say(tvc, None, Source::Harness, passed);
    let busy = agents as f64 / 64.0;
    let mut look = 0.0;
    while look < tvc {
        let middle = look > launched && look < together;
        let load = if middle { 0.15 + 0.8 * busy } else { 0.2 };
        let sample = HostSample {
            cpu: Some((load + from(-0.06, 0.06)).clamp(0.0, 1.0)),
            gpu: Some(from(0.02, 0.08)),
            memory_used_bytes: Some(((14.0 + 30.0 * if middle { busy } else { 0.1 }) * 1_073_741_824.0) as u64),
            swap_used_bytes: Some(0),
            power_w: Some(12.0 + 40.0 * load),
            memory_pressure: Some(if middle && busy > 0.5 && (0.5..0.75).contains(&(look / tvc)) {
                Pressure::Warning
            } else {
                Pressure::Normal
            }),
            thermal: Some(if middle && busy > 0.5 && look / tvc > 0.3 { Thermal::Fair } else { Thermal::Nominal }),
            temperature_c: Some(48.0 + 60.0 * load * (look / tvc).min(0.8)),
            ..HostSample::default()
        };
        script.say(look, None, Source::Host, Body::HostSample(sample));
        look += 5_000.0;
    }
    script.finish(delivered, tvc, usage)
}

/// Writes the runs of the demo into this lab, and says which ones. Those that are there already are written again.
pub fn write(lab: &Lab) -> Result<Vec<RunId>> {
    let mut written = Vec::new();
    for one in runs() {
        let folder = lab.run(&one.record.run_id);
        ours(lab, &one.record.run_id)?;
        std::fs::create_dir_all(&folder).with_context(|| folder.display().to_string())?;
        if !one.events.is_empty() {
            let path = folder.join(lab_store::EVENTS);
            if path.exists() {
                std::fs::remove_file(&path).with_context(|| path.display().to_string())?;
            }
            let mut out = Writer::open(&path)?;
            for event in &one.events {
                out.write(event)?;
            }
        }
        one.record.write(&folder)?;
        written.push(one.record.run_id);
    }
    Ok(written)
}

/// The folders of the demo that are in this lab.
pub fn there(lab: &Lab) -> Result<Vec<RunId>> {
    let mut found = Vec::new();
    for one in runs() {
        if ours(lab, &one.record.run_id)? {
            found.push(one.record.run_id);
        }
    }
    Ok(found)
}

/// Whether the folder of this run is there. If it is of something else, it is not ours to touch.
fn ours(lab: &Lab, run: &RunId) -> Result<bool> {
    let folder = lab.run(run);
    match std::fs::symlink_metadata(&folder) {
        Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(problem) => return Err(problem).with_context(|| folder.display().to_string()),
        Ok(what) if !what.is_dir() => bail!("{} is not a folder of the demo", folder.display()),
        Ok(_) => {}
    }
    match RunRecord::read(&folder) {
        Ok(record) if record.dataset != Dataset::Demo => bail!("{} is a run that is not of the demo", folder.display()),
        _ => Ok(true),
    }
}

/// Takes the demo out of the lab.
pub fn remove(lab: &Lab) -> Result<Vec<RunId>> {
    let there = there(lab)?;
    let runs = lab_core::folder::Folder::open(lab.runs()).with_context(|| lab.runs().display().to_string());
    if there.is_empty() {
        return Ok(there);
    }
    let runs = runs?;
    for run in &there {
        runs.remove(run.as_str()).with_context(|| lab.run(run).display().to_string())?;
    }
    Ok(there)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::experiment::{Judged, report};
    use lab_stats::Bootstrap;

    #[test]
    fn the_breakdown_adds_up_to_the_example() {
        let one = breakdown();
        assert!((one.record.tvc_ms.unwrap() - 142_800.0).abs() < 1e-6);
        let trace = Trace::of(&one.events);
        assert!((trace.metrics["tvc_ms"].value().unwrap() - 142_800.0).abs() < 1.0, "{:?}", trace.metrics["tvc_ms"]);
        let phases = trace.view(100).phases_ms;
        for (phase, time) in [
            (lab_trace::Phase::Generation, 71_200.0),
            (lab_trace::Phase::Build, 29_400.0),
            (lab_trace::Phase::Tools, 12_100.0),
            (lab_trace::Phase::Hooks, 3_100.0),
            (lab_trace::Phase::Waiting, 18_200.0 + 6_400.0),
            (lab_trace::Phase::Runtime, 1_900.0 + 500.0),
        ] {
            assert!((phases[&phase] - time).abs() < 1.0, "{phase:?}: {} and not {time}", phases[&phase]);
        }
    }

    #[test]
    fn the_scoreboard_is_the_example() {
        let experiment = experiment().expect("the definition is right");
        assert_eq!(experiment.problems(), Vec::<String>::new());
        let runs: Vec<RunRecord> =
            runs().into_iter().map(|one| one.record).filter(|run| run.experiment.is_some()).collect();
        assert!(runs.iter().all(|run| run.dataset == Dataset::Demo && run.run_id.as_str().starts_with(PREFIX)));
        let quick = Bootstrap { resamples: 500, ..Bootstrap::default() };
        let judged = Judged { experiment: Some(experiment.clone()), ..Judged::default() };
        let report = report(&judged, &experiment.id, Dataset::Demo, runs, &BTreeMap::new(), None, &quick);
        let median = |arm: usize| report.arms[arm].side.summary.as_ref().unwrap().median;
        assert_eq!((median(0), median(1)), (BASELINE_MS, CANDIDATE_MS));
        assert_eq!((report.arms[0].side.accepted, report.arms[0].side.runs), (9, 10));
        assert_eq!(report.arms[1].medians["agents_peak"].0, 48.0);
        assert_eq!(report.arms[1].medians["tps_task"].0, 2840.0);
        let speedup = report.against[0].verdict.as_ref().unwrap().comparison.speedup.unwrap();
        assert_eq!(format!("{:.2}", speedup.estimate), "2.45");
    }

    #[test]
    fn the_timeline_has_all_its_agents() {
        for one in runs().into_iter().filter(|one| one.record.experiment.is_some() && !one.events.is_empty()) {
            let trace = Trace::of(&one.events);
            let told = trace.metrics["tvc_ms"].value().copied().unwrap();
            assert!((told - one.record.tvc_ms.unwrap()).abs() < 1.0);
            let peak = one.record.metrics["agents_peak"].value().copied().unwrap();
            assert_eq!(trace.metrics["agents_peak"].value(), Some(&peak));
            assert_eq!(trace.agents.len(), peak as usize + 1);
        }
    }
}
