//! The real Claude Code with everything of ours around it, against `cc-sim`, which knows what really happened.
//!
//! Only where `CC_E2E_CLAUDE` says which `claude` to start, as `.github/workflows/e2e.yml` does. `CC_E2E_OUT` is a folder
//! to leave there what was seen.

use cc_profiler::{Finished, Input, Launch, Output, Recorder, launch, setup};
use cc_sim::{Options, Scenario, Server};
use lab_core::event::{Body, Event, Source, Usage};
use lab_core::{AgentId, RequestId};
use lab_trace::{Kind, Trace, Who};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

struct Played {
    finished: Finished,
    /// What everybody saw, without the simulated provider.
    events: Vec<Event>,
    /// What the simulated provider knows.
    truth: Vec<Event>,
    trace: Trace,
}

/// Nothing if there is no Claude Code here.
async fn play(name: &str, scenario: &str, more: &[&str], variables: &[(&str, &str)]) -> Option<Played> {
    let Some(claude) = std::env::var_os("CC_E2E_CLAUDE") else {
        eprintln!("skipped: CC_E2E_CLAUDE does not say where a Claude Code is");
        return None;
    };
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let folder = work.path().canonicalize().unwrap();
    let out = std::env::var_os("CC_E2E_OUT").map_or_else(|| home.path().join("out"), PathBuf::from);
    let out = out.join(format!("profiler-{name}"));
    std::fs::create_dir_all(&out).unwrap();
    let values = [("dir".to_owned(), folder.to_str().unwrap().to_owned())].into();
    let truth = out.join("truth.jsonl");
    let options = Options { events: Some(truth.clone()), run_id: Some("r-e2e".into()), ..Default::default() };
    let server = Server::start(Scenario::parse(scenario, &values).unwrap(), options).await.unwrap();

    let settings = setup::hooks(Path::new(env!("CARGO_BIN_EXE_cc-profiler")), None).to_string();
    let fixed = [
        "-p",
        "Do what the scenario says.",
        "--model",
        "claude-opus-5-6",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--permission-mode",
        "bypassPermissions",
        "--settings",
        &settings,
    ];
    let mut what = Launch::new(claude, fixed.iter().chain(more));
    what.clean = true;
    what.folder = Some(folder);
    what.input = Input::Nothing;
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
    for (name, value) in variables {
        what = what.variable(name, value);
    }
    let path = out.join("events.jsonl");
    let recorder = Recorder::open(&path, Some("r-e2e".into()), Some("h-e2e".into())).unwrap();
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
    for (name, value) in &trace.metrics {
        eprintln!("{name}: {value:?}");
    }
    eprintln!("notes: {:#?}", trace.notes);
    assert!(report.good(), "{report:?}");
    assert_eq!((finished.exit_code, finished.stopped), (Some(0), None));
    Some(Played { finished, events, truth: read(&truth), trace })
}

/// The tokens of each request that ended, by its name.
fn usages(events: &[Event], source: Source) -> BTreeMap<RequestId, Usage> {
    events
        .iter()
        .filter(|event| event.source == source)
        .filter_map(|event| match &event.body {
            Body::RequestFinished(finished) => Some((event.request_id.clone()?, finished.usage)),
            _ => None,
        })
        .collect()
}

fn agents(events: &[Event], source: Source) -> BTreeSet<AgentId> {
    events.iter().filter(|event| event.source == source).filter_map(|event| event.agent_id.clone()).collect()
}

fn count(events: &[Event], source: Source, is: fn(&Body) -> bool) -> usize {
    events.iter().filter(|event| event.source == source && is(&event.body)).count()
}

fn known(trace: &Trace, name: &str) -> f64 {
    *trace.metrics[name].value().unwrap_or_else(|| panic!("{name}: {:?}", trace.metrics[name]))
}

#[tokio::test(flavor = "multi_thread")]
async fn every_source_sees_what_really_happened() {
    let scenario = include_str!("../../cc-sim/scenarios/three-agents.toml");
    let Some(Played { finished, events, truth, trace }) = play("agents", scenario, &[], &[]).await else { return };

    // The telemetry sees every request, with its tokens. The stream only those of the main agent, and with the right
    // tokens too.
    let real = usages(&truth, Source::Sim);
    assert!(real.len() >= 10, "{}", real.len());
    assert_eq!(usages(&events, Source::Otel), real);
    let of_main = usages(&events, Source::Cli);
    assert!(of_main.len() >= 4 && of_main.iter().all(|(id, usage)| real[id] == *usage), "{of_main:?}");
    let total: Usage = real.values().copied().sum();
    let last = events.iter().rev().find_map(|event| match (&event.body, event.source) {
        (Body::SessionFinished(session), Source::Cli) => session.usage,
        _ => None,
    });
    assert_eq!(last, Some(total));

    // Everybody gives the agents the same names.
    let real_agents = agents(&truth, Source::Sim);
    assert_eq!(real_agents.len(), 3);
    for source in [Source::Cli, Source::Otel, Source::Hook] {
        assert_eq!(agents(&events, source), real_agents, "{source:?}");
        let tools = count(&events, source, |body| matches!(body, Body::ToolFinished { ok: Some(true), .. }));
        assert_eq!(tools, 8, "{source:?}");
    }
    // The hooks that nobody waits for arrive all the same.
    assert_eq!(count(&events, Source::Hook, |body| matches!(body, Body::ToolStarted { .. })), 8);
    assert_eq!(count(&events, Source::Hook, |body| matches!(body, Body::AgentStarted { .. })), 3);
    assert_eq!(count(&events, Source::Hook, |body| matches!(body, Body::SessionFinished(_))), 1);
    // The stream and the hooks give the same fingerprint to the same input.
    let inputs = |source: Source| -> BTreeMap<_, _> {
        let of_source = events.iter().filter(|event| event.source == source);
        of_source
            .filter_map(|event| match &event.body {
                Body::ToolStarted { input: Some(input), .. } => Some((event.tool_call_id.clone()?, input.clone())),
                _ => None,
            })
            .collect()
    };
    assert_eq!(inputs(Source::Cli), inputs(Source::Hook));

    // The times of the telemetry are on our clock: a request leaves before the provider has it, and not long before.
    let begins = |events: &[Event], source: Source| -> BTreeMap<RequestId, u64> {
        let of_source = events.iter().filter(|event| event.source == source);
        of_source
            .filter(|event| matches!(event.body, Body::RequestStarted { .. }))
            .filter_map(|event| Some((event.request_id.clone()?, event.at.mono_ns)))
            .collect()
    };
    let left = begins(&events, Source::Otel);
    for (id, arrived) in begins(&truth, Source::Sim) {
        let way = (arrived as f64 - left[&id] as f64) / 1e6;
        assert!((-5.0..500.0).contains(&way), "{id}: {way} ms");
    }
    assert!(finished.first_delivery().unwrap().mono_ns > finished.prompted.mono_ns);
    assert!(finished.telemetry.unwrap().taken >= 3);

    // And what all of it means.
    assert_eq!(trace.timeline.requests.len(), real.len());
    assert_eq!(trace.agents.len(), 4);
    assert_eq!(known(&trace, "agents"), 3.0);
    let peak = known(&trace, "agents_peak");
    assert!((1.0..=3.0).contains(&peak), "{peak}");
    assert_eq!(known(&trace, "requests"), real.len() as f64);
    assert_eq!(known(&trace, "requests_failed"), 0.0);
    let tokens = ["input_tokens", "output_tokens", "cache_read_tokens", "cache_write_tokens"];
    let said = tokens.map(|name| known(&trace, name) as u64);
    assert_eq!(said, [total.input, total.output, total.cache_read, total.cache_write]);
    let tools: Vec<_> = trace.timeline.of(Kind::Tool).map(|(_, piece)| piece).collect();
    assert_eq!(tools.len(), 8);
    assert_eq!(tools.iter().filter(|piece| matches!(piece.who, Who::Agent(_))).count(), 3);
    for name in ["phase_generation_ms", "phase_waiting_ms", "phase_tools_ms"] {
        assert!(known(&trace, name) > 0.0, "{name}");
    }
    assert!(known(&trace, "max_rss_bytes") > 50e6);

    // What anybody said is nowhere.
    let written = serde_json::to_string(&events).unwrap();
    for private in ["hello from", "PART-", "Three agents", "Everything is done", "wc -c", "scenario says"] {
        assert!(!written.contains(private), "{private}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_fails_is_counted_as_it_was() {
    let scenario = include_str!("../../cc-sim/scenarios/bad-day.toml");
    let Some(Played { events, truth, trace, .. }) = play("retries", scenario, &[], &[]).await else { return };
    let statuses = |events: &[Event], source: Source| -> Vec<Option<u16>> {
        let of_source = events.iter().filter(|event| event.source == source);
        of_source
            .filter_map(|event| match &event.body {
                Body::RequestFailed(failed) => Some(failed.status),
                _ => None,
            })
            .collect()
    };
    assert_eq!(statuses(&truth, Source::Sim), [Some(529), Some(429), None]);
    assert_eq!(statuses(&events, Source::Cli), statuses(&truth, Source::Sim));
    assert_eq!(known(&trace, "requests"), 1.0);
    assert_eq!(known(&trace, "retries"), 3.0);
    assert_eq!(known(&trace, "throttled"), 2.0);
    assert!(known(&trace, "backoff_ms") > 1000.0);
    // The first event is of the last try, and not of the first one.
    let first = |events: &[Event], source: Source| {
        let of_source = events.iter().rev().filter(|event| event.source == source);
        of_source.filter(|event| event.body == Body::RequestFirstEvent).map(|event| event.at.mono_ns).next().unwrap()
    };
    let late = (first(&events, Source::Otel) as f64 - first(&truth, Source::Sim) as f64) / 1e6;
    assert!((-50.0..200.0).contains(&late), "{late} ms");
}

/// An agent for which the main one waits, commands of many kinds, and one that fails.
const WORK: &str = r#"
[[rule]]
name = "commands"
expected = true
when = { agent = "main", turn = 1 }
answer = [
  { tool = "Bash", input = { command = "cargo test --help", description = "a" } },
  { tool = "Bash", input = { command = "cargo build --help", description = "b" } },
  { tool = "Bash", input = { command = "make --version", description = "c" } },
  { tool = "Bash", input = { command = "npm --version", description = "d" } },
  { tool = "Bash", input = { command = "python3 -m pytest --version", description = "e" } },
  { tool = "Bash", input = { command = "git status", description = "f" } },
  { tool = "Bash", input = { command = "ls -la && grep -r x .", description = "g" } },
  { tool = "Bash", input = { command = "exit 3", description = "h" } },
  { tool = "Read", input = { file_path = "${dir}/nothing" } },
]

[[rule]]
name = "an agent, and wait for it"
expected = true
when = { agent = "main", turn = 2 }
answer = [{ tool = "Agent", input = { description = "x", prompt = "PART", subagent_type = "general-purpose", run_in_background = false } }]

[[rule]]
name = "the agent"
expected = true
when = { agent = "sub" }
answer = [{ tokens = 30 }]
first_event_ms = 200

[[rule]]
name = "end"
expected = true
when = { agent = "main", turn = 3 }
answer = [{ text = "Done." }]
"#;

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_that_somebody_waits_for_and_commands_of_all_kinds() {
    // As cc-bench has it: nothing that is not needed leaves the machine.
    let hermetic = [("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")];
    let Some(Played { events, trace, .. }) = play("work", WORK, &[], &hermetic).await else { return };
    for event in &events {
        if let Body::Span(span) = &event.body
            && span.name == "claude_code.tool"
        {
            let get = |name: &str| span.attributes.get(name).map(ToString::to_string).unwrap_or_default();
            eprintln!("{} {} {}", get("tool_name"), get("bash_command_class"), get("bash_argv0"));
        }
    }
    for source in [Source::Cli, Source::Hook, Source::Otel] {
        assert_eq!(count(&events, source, |body| matches!(body, Body::AgentFinished { .. })), 1, "{source:?}");
    }
    let failed = trace.timeline.of(Kind::Tool).filter(|(_, piece)| piece.ok == Some(false)).count();
    assert!(failed >= 2, "{failed}");
    assert!(known(&trace, "parent_wait_ms") >= 200.0);
    assert!(known(&trace, "phase_build_ms") > 0.0);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_sent_to_us_does_not_depend_on_what_is_sent_to_others() {
    // The documents say that these stop the telemetry. They mean what goes to Anthropic, and whoever measures needs them.
    let scenario = "[[rule]]\nname = \"a\"\nanswer = [{ text = \"Hi.\" }]";
    for name in ["DISABLE_TELEMETRY", "DO_NOT_TRACK", "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC"] {
        let folder = format!("silent-{name}");
        let Some(played) = play(&folder, scenario, &[], &[(name, "1")]).await else { return };
        let taken = played.finished.telemetry.unwrap().taken;
        eprintln!("{name}: {taken} requests with telemetry");
        assert!(taken > 0, "{name} keeps it quiet");
    }
}

#[test]
fn it_knows_every_name_that_we_use() {
    let Some(claude) = std::env::var_os("CC_E2E_CLAUDE") else { return };
    let check = setup::check(OsStr::new(&claude)).unwrap();
    assert_eq!(check.missing, [""; 0], "{check:?}");
}
