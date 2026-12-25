//! Starts the real Claude Code with everything of ours around it, against `cc-sim`, which knows what really happened.
//!
//! Only where `CC_E2E_CLAUDE` says which `claude` to start, as `.github/workflows/e2e.yml` does. `CC_E2E_OUT` is a folder
//! to leave there what was seen.

#![allow(dead_code, reason = "each program of tests uses a part of it")]

use cc_profiler::{Finished, Input, Launch, Output, Recorder, launch, setup};
use cc_sim::{Options, Report, Scenario, Server};
use lab_core::event::{Body, Event, Source, Usage};
use lab_core::{AgentId, RequestId};
use lab_trace::Trace;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What to play, and with what around it.
pub struct Play<'a> {
    /// Of the folder where everything stays.
    pub name: &'a str,
    pub scenario: &'a str,
    /// More arguments, and more variables. These win over ours.
    pub arguments: Vec<String>,
    pub variables: Vec<(&'a str, String)>,
    pub mode: &'a str,
    /// What somebody says, one thing after another, each when the one before has its answer. With nothing here, the task
    /// is in the arguments.
    pub says: Vec<&'a str>,
    /// A hook of somebody else, for `PermissionRequest`: the words of a shell.
    pub decides: Option<&'a str>,
    /// The same, for `PreToolUse`: it can stop a tool that nobody asks about.
    pub guards: Option<&'a str>,
    /// Whether to keep the requests, and what hooks are told, as they are.
    pub whole: bool,
}

impl<'a> Play<'a> {
    pub fn new(name: &'a str, scenario: &'a str) -> Self {
        Self {
            name,
            scenario,
            arguments: Vec::new(),
            variables: Vec::new(),
            mode: "bypassPermissions",
            says: Vec::new(),
            decides: None,
            guards: None,
            whole: false,
        }
    }

    pub fn arguments<T: Into<String>>(mut self, more: impl IntoIterator<Item = T>) -> Self {
        self.arguments.extend(more.into_iter().map(Into::into));
        self
    }

    pub fn variable(mut self, name: &'a str, value: impl Into<String>) -> Self {
        self.variables.push((name, value.into()));
        self
    }
}

pub struct Played {
    pub finished: Finished,
    /// What everybody saw, without the simulated provider.
    pub events: Vec<Event>,
    /// What the simulated provider knows.
    pub truth: Vec<Event>,
    pub trace: Trace,
    pub report: Report,
    /// What it told the hooks, if `whole`.
    pub hooks: Vec<Value>,
}

/// Seconds since 1970, so many from now.
fn from_now(seconds: i64) -> String {
    use lab_core::Clock as _;
    (lab_core::SystemClock.now().utc.as_second() + seconds).to_string()
}

fn lines(path: &Path) -> Vec<Value> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines().filter(|line| !line.trim().is_empty()).map(|line| serde_json::from_str(line).unwrap()).collect()
}

/// Our hooks, and with them those that keep what they are told and those that decide.
fn settings(play: &Play<'_>, hooks: &Path) -> Value {
    let mut all = setup::hooks(Path::new(env!("CARGO_BIN_EXE_cc-profiler")), None);
    if play.whole {
        // One write for each line, because several can come at once.
        let keep = format!("said=$(cat); printf '%s\\n' \"$said\" >> '{}'", hooks.display());
        for event in all["hooks"].as_object_mut().unwrap().values_mut() {
            let mut one = json!({ "type": "command", "command": keep, "timeout": 5 });
            if event[0]["hooks"][0]["async"] == true {
                one["async"] = json!(true);
            }
            event[0]["hooks"].as_array_mut().unwrap().push(one);
        }
    }
    for (moment, words) in [("PermissionRequest", play.decides), ("PreToolUse", play.guards)] {
        let Some(words) = words else { continue };
        let one = json!({ "type": "command", "command": words, "timeout": 30 });
        all["hooks"][moment][0]["hooks"].as_array_mut().unwrap().push(one);
    }
    all
}

/// Nothing if there is no Claude Code here.
pub async fn play(play: Play<'_>) -> Option<Played> {
    let Some(claude) = std::env::var_os("CC_E2E_CLAUDE") else {
        eprintln!("skipped: CC_E2E_CLAUDE does not say where a Claude Code is");
        return None;
    };
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let folder = work.path().canonicalize().unwrap();
    let out = std::env::var_os("CC_E2E_OUT").map_or_else(|| home.path().join("out"), PathBuf::from);
    let out = out.join(format!("profiler-{}", play.name));
    std::fs::create_dir_all(&out).unwrap();
    let values = [
        ("dir".to_owned(), folder.to_str().unwrap().to_owned()),
        ("soon".to_owned(), from_now(3_600)),
        ("later".to_owned(), from_now(300_000)),
    ];
    let truth = out.join("truth.jsonl");
    let keep_requests = play.whole.then(|| out.join("requests"));
    let options =
        Options { events: Some(truth.clone()), run_id: Some("r-e2e".into()), keep_requests, ..Default::default() };
    let server = Server::start(Scenario::parse(play.scenario, &values.into()).unwrap(), options).await.unwrap();

    let hooks = out.join("hooks.jsonl");
    let settings = settings(&play, &hooks).to_string();
    let mut arguments: Vec<String> = vec!["-p".into()];
    if play.says.is_empty() {
        arguments.push("Do what the scenario says.".into());
    } else {
        arguments.extend(["--input-format".into(), "stream-json".into()]);
    }
    let fixed = ["--model", "claude-opus-5-6", "--output-format", "stream-json", "--verbose"];
    let fixed = fixed.into_iter().chain(["--include-partial-messages", "--permission-mode", play.mode]);
    arguments.extend(fixed.chain(["--settings", &settings]).map(str::to_owned));
    arguments.extend(play.arguments.iter().cloned());

    let mut what = Launch::new(claude, arguments);
    what.clean = true;
    what.folder = Some(folder);
    what.has_task = true;
    what.stream = true;
    what.own_group = true;
    what.limit = Some(Duration::from_secs(120));
    what.key = Some(home.path().join("seal.key"));
    what.look_at_program = Some(Duration::from_millis(50));
    what.stdout = Output::File(out.join("stdout.jsonl"));
    what.stderr = Output::File(out.join("stderr.txt"));
    let mut what = what
        .variable("PATH", std::env::var_os("PATH").unwrap_or_default())
        .variable("HOME", home.path())
        .variable("ANTHROPIC_BASE_URL", server.url())
        .variable("ANTHROPIC_API_KEY", cc_sim::key::DUMMY)
        .variable("DISABLE_AUTOUPDATER", "1")
        .variable("CLAUDE_CODE_DISABLE_FAST_MODE", "1")
        .variable("CLAUDE_CODE_OTEL_DIAG_STDERR", "1");
    for (name, value) in &play.variables {
        what = what.variable(name, value);
    }
    let path = out.join("events.jsonl");
    let mut recorder = Recorder::open(&path, Some("r-e2e".into()), Some("h-e2e".into())).unwrap();
    what.input = Input::Nothing;
    if !play.says.is_empty() {
        let mut left: VecDeque<Vec<u8>> = play
            .says
            .iter()
            .map(|words| {
                let message = json!({ "role": "user", "content": words });
                format!("{}\n", json!({ "type": "user", "message": message })).into_bytes()
            })
            .collect();
        let (say, input) = Input::fed();
        what.input = input;
        say.send(left.pop_front().unwrap()).unwrap();
        let mouth = Mutex::new((Some(say), left));
        recorder = recorder.listen(move |event| {
            let turn = matches!(&event.body, Body::SessionFinished(session) if !session.by_itself);
            if !turn || event.source != Source::Cli {
                return;
            }
            let mut mouth = mouth.lock().unwrap();
            match mouth.1.pop_front() {
                Some(next) => drop(mouth.0.as_ref().map(|say| say.send(next))),
                // Nobody has anything more to say, and that ends it.
                None => mouth.0 = None,
            }
        });
    }
    let finished = launch(what, Arc::new(recorder), std::future::pending()).await.unwrap();
    let report = server.stop().await;
    eprintln!("{finished:#?}\n{}", std::fs::read_to_string(out.join("stderr.txt")).unwrap());
    let read = |path: &Path| {
        let (events, broken) = lab_core::jsonl::read_all::<Event>(path).unwrap();
        assert_eq!(broken, 0);
        events
    };
    let events = read(&path);
    let trace = Trace::of(&events);
    std::fs::write(out.join("trace.json"), serde_json::to_vec_pretty(&trace).unwrap()).unwrap();
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    for (name, value) in &trace.metrics {
        eprintln!("{name}: {value:?}");
    }
    eprintln!("notes: {:#?}\n{report:#?}", trace.notes);
    let truth = read(&truth);
    Some(Played { finished, events, truth, trace, report, hooks: lines(&hooks) })
}

/// The tokens of each request that ended, by its name.
pub fn usages(events: &[Event], source: Source) -> BTreeMap<RequestId, Usage> {
    events
        .iter()
        .filter(|event| event.source == source)
        .filter_map(|event| match &event.body {
            Body::RequestFinished(finished) => Some((event.request_id.clone()?, finished.usage)),
            _ => None,
        })
        .collect()
}

pub fn agents(events: &[Event], source: Source) -> BTreeSet<AgentId> {
    events.iter().filter(|event| event.source == source).filter_map(|event| event.agent_id.clone()).collect()
}

pub fn count(events: &[Event], source: Source, is: fn(&Body) -> bool) -> usize {
    events.iter().filter(|event| event.source == source && is(&event.body)).count()
}

pub fn known(trace: &Trace, name: &str) -> f64 {
    *trace.metrics[name].value().unwrap_or_else(|| panic!("{name}: {:?}", trace.metrics[name]))
}
