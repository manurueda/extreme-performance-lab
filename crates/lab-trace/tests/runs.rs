//! Runs written by hand, whose numbers anybody can check with a pencil.

mod common;

use common::*;
use lab_core::event::{
    Body, ChunkOf, Event, HostSample, Metric, ProcessSample, ProgramSample, RequestFailed, RequestFinished,
    SessionFinished, SessionStarted, Source,
};
use lab_core::private::Sealed;
use lab_core::run::Outcome;
use lab_core::{AgentId, Observed};
use lab_trace::{Edge, Kind, Phase, ProgramKind, Trace, Who};
use serde_json::json;

fn is(id: &str) -> Who {
    Who::Agent(AgentId::from(id))
}

/// One agent: it reads, runs the tests, answers, and the work is right.
fn alone() -> Vec<Event> {
    vec![
        prompt(),
        saw(500, Source::Cli, Body::SessionStarted(SessionStarted::default())),
        llm("req_1", (1000, 5000), 1000, [100, 300, 0, 1000]),
        tool("toolu_1", "Read", (5000, 7000)),
        span(
            "tool",
            "s-t2",
            None,
            (5000, 9000),
            json!({
                "tool_name": "Bash", "tool_use_id": "toolu_2", "bash_command_class": "test",
            }),
        ),
        span("tool.blocked_on_user", "s-p2", Some("s-t2"), (5000, 5500), json!({"decision": "accept"})),
        span("tool.execution", "s-e2", Some("s-t2"), (5500, 9000), json!({"tool_use_id": "toolu_2", "success": true})),
        llm("req_2", (9000, 12000), 500, [10, 250, 1000, 100]),
        saw(12100, Source::Harness, Body::FirstDelivery),
        saw(12200, Source::Harness, Body::CheckStarted { check: "tests".into() }),
        saw(14000, Source::Harness, Body::CheckFinished { check: "tests".into(), passed: true, exit_code: Some(0) }),
        accepted(14000),
    ]
}

/// What the stream and the hooks say of [`alone`], some milliseconds later.
fn alone_again() -> Vec<Event> {
    vec![
        saw(2004, Source::Cli, Body::RequestFirstEvent).request("msg_1"),
        finished(4000, Source::Cli, "msg_1", [100, 1, 0, 1000]),
        finished(5006, Source::Cli, "msg_1", [100, 1, 0, 1000]),
        started(5007, Source::Cli, "toolu_1", "Read"),
        started(5007, Source::Cli, "toolu_2", "Bash"),
        started(5009, Source::Hook, "toolu_1", "Read"),
        started(5011, Source::Hook, "toolu_2", "Bash"),
        saw(5012, Source::Hook, Body::PermissionAsked { tool: "Bash".into() }),
        ended(7008, Source::Hook, "toolu_1", "Read"),
        ended(9008, Source::Hook, "toolu_2", "Bash"),
        ended(7015, Source::Cli, "toolu_1", "Read"),
        ended(9015, Source::Cli, "toolu_2", "Bash"),
        saw(9505, Source::Cli, Body::RequestFirstEvent).request("msg_2"),
        finished(12004, Source::Cli, "msg_2", [10, 1, 1000, 100]),
    ]
}

#[test]
fn one_agent() {
    let trace = Trace::of(&alone());
    whole(&trace);
    assert_eq!(trace.path.estimated, None);
    assert_eq!(
        phases(&trace),
        [
            (Phase::Validation, 1800),
            (Phase::Permission, 500),
            (Phase::Build, 3500),
            (Phase::Waiting, 1500),
            (Phase::Generation, 5500),
            (Phase::Runtime, 1200),
        ]
    );
    for (name, expected) in [
        ("tvc_ms", 14000.0),
        ("first_request_ms", 1000.0),
        ("first_delivery_ms", 12100.0),
        ("validation_ms", 1800.0),
        ("input_tokens", 110.0),
        ("output_tokens", 550.0),
        ("cache_share", 1000.0 / 2210.0),
        ("tps_active", 100.0),
        ("tps_task", 550.0 / 14.0),
        ("ttft_ms_p50", 750.0),
        ("input_tps", 2210.0 / 1.5),
        ("requests", 2.0),
        ("requests_failed", 0.0),
        ("retries", 0.0),
        ("agents", 0.0),
        ("agents_peak", 0.0),
        ("parent_wait_ms", 0.0),
        ("phase_build_ms", 3500.0),
        ("phase_hooks_ms", 0.0),
    ] {
        measured(&trace, name, expected);
    }
    // Two samples have no p95, nobody showed the pieces of the answers, and nobody looked at the machine.
    for name in
        ["ttft_ms_p95", "tps_peak_1s", "chunk_gap_ms_p50", "agents_mean", "consolidation_ms", "cpu_ratio", "queue_ms"]
    {
        unknown(&trace, name);
    }
}

#[test]
fn three_sources_of_one_run_are_one_run() {
    let mut events = alone();
    events.extend(alone_again());
    // The telemetry can tell it all again as events.
    events.push({
        let done = RequestFinished {
            usage: usage([100, 300, 0, 1000]),
            duration_ms: Some(4000.0),
            ttft_ms: Some(1000.0),
            ..Default::default()
        };
        saw(5000, Source::Otel, Body::RequestFinished(done)).request("req_1")
    });
    let (one, three) = (Trace::of(&alone()), Trace::of(&events));
    whole(&three);
    assert_eq!(phases(&one), phases(&three));
    // The spans say how one of the two tools ended, and the others how both did.
    estimated(&one, "tool_errors", 0.0);
    measured(&three, "tool_errors", 0.0);
    // Nor who allowed the first one, and only the hook says that somebody was asked about the other.
    estimated(&one, "permissions_asked", 0.0);
    estimated(&three, "permissions_asked", 1.0);
    for (name, value) in
        one.metrics.iter().filter(|(name, _)| !["tool_errors", "permissions_asked"].contains(&&***name))
    {
        // Three clocks, and the one that we believe says the same as when it was alone.
        assert_eq!(value, &three.metrics[name], "{name}");
    }
    let (_, request) = three.timeline.of(Kind::Request).next().unwrap();
    assert_eq!(request.seen_by, [Source::Cli, Source::Otel]);
    assert!(request.joined.is_some(), "msg_1 and req_1 have no name in common, and nobody says how they were joined");
    let tools: Vec<_> = three.timeline.of(Kind::Tool).collect();
    assert_eq!(tools.len(), 2);
    assert!(tools.iter().all(|(_, t)| t.seen_by.len() == 3 && t.joined.is_none()));
    assert_eq!(three.timeline.of(Kind::Permission).count(), 1);
}

#[test]
fn only_the_stream() {
    let session = SessionFinished {
        ok: Some(true),
        usage: Some(usage([20, 500, 800, 180])),
        cost_usd: Some(0.5),
        ..Default::default()
    };
    let mut events = vec![
        prompt(),
        saw(400, Source::Cli, Body::SessionStarted(SessionStarted::default())),
        saw(2000, Source::Cli, Body::RequestFirstEvent).request("msg_1"),
        finished(4000, Source::Cli, "msg_1", [10, 1, 0, 180]),
        started(4000, Source::Cli, "toolu_1", "Bash"),
        ended(6000, Source::Cli, "toolu_1", "Bash"),
        finished(8000, Source::Cli, "msg_2", [10, 1, 180, 0]),
        saw(8100, Source::Cli, Body::SessionFinished(session)),
    ];
    events.extend((0..5).map(|n| {
        let body = Body::StreamChunk { of: ChunkOf::Text, bytes: 10 };
        saw(2000 + n * 100, Source::Cli, body).request("msg_1")
    }));
    let trace = Trace::of(&events);
    whole(&trace);
    // What the stream says that each answer wrote is not a count. What the session says is.
    measured(&trace, "output_tokens", 500.0);
    measured(&trace, "cost_usd", 0.5);
    measured(&trace, "chunk_gap_ms_p50", 100.0);
    measured(&trace, "requests", 2.0);
    estimated(&trace, "first_delivery_ms", 8100.0);
    estimated(&trace, "phase_waiting_ms", 1600.0);
    estimated(&trace, "phase_generation_ms", 2000.0);
    estimated(&trace, "phase_tools_ms", 2000.0);
    // Nobody says when the second answer began, or which commands are builds.
    estimated(&trace, "phase_unknown_ms", 2000.0);
    for name in ["tvc_ms", "phase_build_ms", "ttft_ms_p50", "tps_peak_1s", "phase_permission_ms"] {
        unknown(&trace, name);
    }
    let first = trace.timeline.of(Kind::Request).next().unwrap().1;
    assert!(matches!(first.begin_is, Edge::Estimated(_)));
    assert_eq!(first.end_is, Edge::Said(Source::Cli));
}

/// The main one launches three that go on alone, and waits for the slowest.
fn three_at_once() -> Vec<Event> {
    let mut events = vec![prompt(), llm("req_1", (1000, 2000), 500, [10, 50, 0, 100])];
    for (n, end) in [(1, 10_000), (2, 20_000), (3, 30_000)] {
        let (tool, agent) = (format!("toolu_{n}"), format!("a{n}"));
        let (outside, inside) = (format!("s-{tool}"), format!("e-{tool}"));
        let says = json!({"tool_name": "Agent", "tool_use_id": tool});
        events.push(span("tool", &outside, None, (2000, 2100), says));
        events.push(span("tool.execution", &inside, Some(&outside), (2000, 2100), json!({})));
        events.push(agent_started(2050, &agent));
        let mut request = llm(&format!("req_a{n}"), (2200, end), 800, [10, 100 * n, 0, 100]).agent(&agent);
        if let Body::Span(span) = &mut request.body {
            span.parent_span_id = Some(inside);
        }
        events.push(request);
        events.push(agent_ended(end, &agent));
    }
    events.push(llm("req_2", (30_100, 33_000), 400, [10, 200, 100, 50]));
    events.push(saw(33_000, Source::Harness, Body::FirstDelivery));
    events.push(accepted(33_000));
    events
}

#[test]
fn three_agents_at_once() {
    let trace = Trace::of(&three_at_once());
    whole(&trace);
    measured(&trace, "agents", 3.0);
    measured(&trace, "agents_peak", 3.0);
    measured(&trace, "agents_mean", (7950.0 + 17_950.0 + 27_950.0) / 27_950.0);
    measured(&trace, "agent_first_event_ms_p50", 200.0);
    measured(&trace, "parent_wait_ms", 27_950.0);
    measured(&trace, "consolidation_ms", 3000.0);
    // Only the slowest is on the path. 100 ms before its last request, 150 before its first, 50 to launch it.
    let on_path: Vec<_> = trace.path.segments.iter().filter(|s| s.who != Who::Main).map(|s| s.who.clone()).collect();
    assert!(!on_path.is_empty() && on_path.iter().all(|who| *who == is("a3")), "{on_path:?}");
    assert_eq!(
        phases(&trace),
        [
            (Phase::Waiting, 500 + 800 + 400),
            (Phase::Generation, 500 + 27_000 + 2500),
            (Phase::Runtime, 1000 + 50 + 150 + 100),
        ]
    );
    let third = trace.agents.iter().find(|a| a.who == is("a3")).unwrap();
    assert_eq!((third.parent.clone(), third.depth, third.requests), (Some(Who::Main), 1, 1));
    assert_eq!(third.generating_ms, Observed::Known(27_000.0));
    assert_eq!(third.tps_active.measured(), Some(&(300.0 / 27.0)));
    assert_eq!(trace.agents[0].agents_wait_ms, Observed::Known(27_950.0));
}

#[test]
fn an_agent_inside_of_an_agent() {
    let mut events = vec![
        prompt(),
        started(1000, Source::Hook, "toolu_1", "Agent"),
        agent_started(1100, "a1").tool("toolu_1"),
        started(3000, Source::Hook, "toolu_2", "Agent").agent("a1"),
        agent_started(3100, "a2").tool("toolu_2"),
        agent_ended(7900, "a2"),
        ended(8000, Source::Hook, "toolu_2", "Agent").agent("a1"),
        agent_ended(9900, "a1"),
        ended(10_000, Source::Hook, "toolu_1", "Agent"),
        accepted(11_000),
    ];
    events.push(span(
        "tool",
        "s-3",
        None,
        (4000, 7000),
        json!({
            "tool_name": "Bash", "tool_use_id": "toolu_3", "bash_argv0": "/usr/bin/cargo", "agent_id": "a2",
        }),
    ));
    let trace = Trace::of(&events);
    whole(&trace);
    let depth = |id: &str| trace.agents.iter().find(|a| a.who == is(id)).map(|a| (a.depth, a.parent.clone())).unwrap();
    assert_eq!(depth("a1"), (1, Some(Who::Main)));
    assert_eq!(depth("a2"), (2, Some(is("a1"))));
    measured(&trace, "agents_peak", 2.0);
    let build: Vec<_> = trace.path.segments.iter().filter(|s| s.phase == Phase::Build).collect();
    assert_eq!(build.len(), 1);
    assert_eq!((&build[0].who, build[0].end_ns - build[0].begin_ns), (&is("a2"), 3_000_000_000));
    // No source tells of requests, so nobody knows whether somebody thought between the tools.
    assert!(value(&trace, "phase_unknown_ms") > 0.0);
    unknown(&trace, "requests");
    unknown(&trace, "parent_wait_ms");
    unknown(&trace, "phase_generation_ms");
}

#[test]
fn agents_that_nobody_saw_begin_are_an_estimate() {
    let events = vec![
        prompt(),
        started(1000, Source::Cli, "toolu_1", "Task"),
        started(2000, Source::Cli, "toolu_2", "Read").agent("toolu_1"),
        ended(3000, Source::Cli, "toolu_2", "Read").agent("toolu_1"),
        ended(4000, Source::Cli, "toolu_1", "Task"),
        accepted(5000),
    ];
    let trace = Trace::of(&events);
    whole(&trace);
    measured(&trace, "agents", 1.0);
    estimated(&trace, "agents_peak", 1.0);
    assert_eq!(trace.agents[1].life_ms.value(), Some(&3000.0));
}

fn retry(at: u64, status: u16, attempt: u32, wait: f64) -> Event {
    let failed =
        RequestFailed { status: Some(status), attempt: Some(attempt), retry_in_ms: Some(wait), ..Default::default() };
    saw(at, Source::Cli, Body::RequestFailed(failed))
}

#[test]
fn tries_are_of_one_request() {
    let done = RequestFinished {
        usage: usage([100, 90, 0, 0]),
        duration_ms: Some(9000.0),
        ttft_ms: Some(8000.0),
        attempts: Some(3),
        ..Default::default()
    };
    let events = vec![
        prompt(),
        retry(2000, 529, 1, 1000.0),
        retry(3500, 429, 2, 2000.0),
        saw(9002, Source::Cli, Body::RequestFirstEvent).request("msg_1"),
        finished(10_004, Source::Cli, "msg_1", [100, 1, 0, 0]),
        saw(10_000, Source::Otel, Body::RequestFinished(done)).request("req_1"),
        accepted(10_000),
    ];
    let trace = Trace::of(&events);
    whole(&trace);
    measured(&trace, "requests", 1.0);
    measured(&trace, "requests_failed", 0.0);
    measured(&trace, "retries", 2.0);
    measured(&trace, "throttled", 2.0);
    measured(&trace, "backoff_ms", 3000.0);
    assert_eq!(
        phases(&trace),
        [(Phase::Backoff, 3000), (Phase::Waiting, 5000), (Phase::Generation, 1000), (Phase::Runtime, 1000),]
    );
    assert_eq!(trace.service.statuses, [("429".to_owned(), 1), ("529".to_owned(), 1)].into());
}

#[test]
fn the_provider_sees_each_try_apart() {
    let failed = |at, id: &str, status| {
        saw(at, Source::Sim, Body::RequestFailed(RequestFailed { status, ..Default::default() })).request(id)
    };
    let asked = |at, id: &str| saw(at, Source::Sim, Body::RequestStarted { model: Some("m".into()) }).request(id);
    let first = |at, id: &str| saw(at, Source::Sim, Body::RequestFirstEvent).request(id);
    let mut events = vec![
        prompt(),
        asked(1000, "req_1"),
        failed(1100, "req_1", Some(529)),
        asked(2100, "req_2"),
        first(2200, "req_2"),
        failed(2300, "req_2", None),
    ];
    let bad = Trace::of(&events);
    whole(&bad);
    measured(&bad, "requests", 1.0);
    measured(&bad, "requests_failed", 1.0);
    measured(&bad, "retries", 1.0);
    let done = RequestFinished {
        usage: usage([5, 50, 0, 0]),
        duration_ms: Some(700.0),
        ttft_ms: Some(200.0),
        ..Default::default()
    };
    events.extend([
        asked(4300, "req_3"),
        first(4500, "req_3"),
        saw(5000, Source::Sim, Body::RequestFinished(done)).request("req_3"),
        accepted(5000),
    ]);
    let good = Trace::of(&events);
    whole(&good);
    measured(&good, "requests", 1.0);
    measured(&good, "requests_failed", 0.0);
    measured(&good, "retries", 2.0);
    measured(&good, "throttled", 1.0);
    measured(&good, "ttft_ms_p50", 200.0);
    measured(&good, "tps_active", 100.0);
    assert_eq!(phases(&good), [(Phase::Waiting, 3500), (Phase::Generation, 500), (Phase::Runtime, 1000)]);
}

#[test]
fn a_request_that_failed_for_good() {
    let failed = RequestFailed { status: Some(529), attempt: Some(4), last: true, ..Default::default() };
    let events = vec![
        prompt(),
        llm("req_1", (1000, 2000), 100, [1, 1, 0, 0]),
        saw(9000, Source::Otel, Body::RequestFailed(failed)).request("req_2"),
        saw(9500, Source::Harness, Body::RunFinished { outcome: Outcome::Failed { why: "no answer".into() } }),
    ];
    let trace = Trace::of(&events);
    whole(&trace);
    measured(&trace, "requests", 2.0);
    measured(&trace, "requests_failed", 1.0);
    measured(&trace, "retries", 3.0);
    // Only the last try says why it failed.
    unknown(&trace, "throttled");
    unknown(&trace, "backoff_ms");
    unknown(&trace, "tvc_ms");
}

fn summary(duration_ms: Option<f64>, ok: Option<bool>) -> Body {
    Body::CompactionFinished { trigger: None, tokens_before: None, tokens_after: None, duration_ms, ok }
}

#[test]
fn a_summary_that_three_saw_is_one_and_explains_the_cache() {
    let done = |duration_ms| summary(duration_ms, None);
    let events = vec![
        prompt(),
        llm("req_1", (100, 1900), 100, [10, 5, 0, 5000]),
        saw(2000, Source::Hook, Body::CompactionStarted { trigger: None }),
        saw(5000, Source::Hook, done(None)),
        saw(5010, Source::Cli, done(None)),
        saw(5000, Source::Otel, done(Some(2900.0))),
        llm("req_2", (5100, 6000), 100, [10, 5, 100, 1000]),
        llm("req_3", (6000, 7000), 100, [10, 5, 1100, 10]),
        accepted(7000),
    ];
    let trace = Trace::of(&events);
    whole(&trace);
    measured(&trace, "compactions", 1.0);
    measured(&trace, "compaction_ms", 2900.0);
    measured(&trace, "phase_compaction_ms", 2900.0);
    let Observed::Known(lost) = &trace.service.cache_lost else { panic!("the cache was told") };
    assert_eq!(lost.len(), 1);
    assert_eq!((lost[0].expected, lost[0].read, lost[0].after_compaction), (5000, 100, true));
}

#[test]
fn a_summary_that_failed_took_time_and_is_none() {
    // The hook that says it began has none for this end, and another one says that something went wrong.
    let failed = |status| Body::RequestFailed(RequestFailed { status, last: true, ..Default::default() });
    let events = vec![
        prompt(),
        llm("req_1", (100, 1900), 100, [10, 5, 0, 5000]),
        saw(2000, Source::Hook, Body::CompactionStarted { trigger: None }),
        saw(2100, Source::Otel, Body::RequestStarted { model: None }).request("req_2"),
        saw(2500, Source::Otel, failed(Some(400))).request("req_2"),
        saw(2550, Source::Hook, failed(None)),
        saw(2600, Source::Cli, summary(None, Some(false))),
        saw(2600, Source::Otel, summary(Some(600.0), Some(false))),
        llm("req_3", (3000, 4000), 100, [10, 5, 5000, 10]),
        accepted(5000),
    ];
    let trace = Trace::of(&events);
    whole(&trace);
    measured(&trace, "compactions", 0.0);
    measured(&trace, "compaction_ms", 600.0);
    measured(&trace, "requests", 3.0);
    measured(&trace, "requests_failed", 1.0);
}

#[test]
fn an_error_that_only_a_hook_tells_of_is_no_request() {
    // The model refused, or had no room to end: the provider answered all the same.
    let error = || saw(2100, Source::Hook, Body::RequestFailed(RequestFailed { last: true, ..Default::default() }));
    let trace = Trace::of(&[prompt(), llm("req_1", (100, 2000), 100, [10, 5, 0, 0]), error(), accepted(3000)]);
    whole(&trace);
    measured(&trace, "requests", 1.0);
    measured(&trace, "requests_failed", 0.0);
    // The stream says nothing of what a subagent asks, so there the hook is all that there is.
    let started = saw(100, Source::Cli, Body::RequestStarted { model: None }).request("req_1");
    let of_main = [prompt(), started, finished(2000, Source::Cli, "req_1", [10, 5, 0, 0])];
    let with = |more: Event| Trace::of(&[of_main.to_vec(), vec![more, accepted(3000)]].concat());
    measured(&with(error()), "requests_failed", 0.0);
    assert_eq!(value(&with(error().agent("a")), "requests_failed"), 1.0);
}

#[test]
fn a_hook_that_decides_is_over_when_it_has_decided() {
    // Claude Code never says that it ended, and what comes after it is not of hooks.
    let hook = Body::HookStarted { hook_event: "PermissionRequest".into(), name: None };
    let inside = |name: &str, id: &str, when| span(name, id, Some("s-toolu_1"), when, json!({"decision": "accept"}));
    let trace = Trace::of(&[
        prompt(),
        tool("toolu_1", "Bash", (1000, 4000)),
        inside("tool.blocked_on_user", "s-b", (1000, 2500)),
        saw(1010, Source::Otel, hook),
        inside("tool.execution", "s-e", (2500, 4000)),
        accepted(5000),
    ]);
    whole(&trace);
    measured(&trace, "phase_permission_ms", 1500.0);
    measured(&trace, "phase_tools_ms", 1500.0);
    measured(&trace, "phase_hooks_ms", 0.0);
}

#[test]
fn what_has_no_end_goes_on_and_does_not_hide_the_rest() {
    let events = vec![
        prompt(),
        llm("req_1", (1000, 2000), 100, [1, 10, 0, 0]),
        started(2000, Source::Hook, "toolu_1", "Bash"),
        llm("req_2", (5000, 8000), 1000, [1, 10, 0, 0]),
        accepted(10_000),
    ];
    let trace = Trace::of(&events);
    whole(&trace);
    let tool = trace.timeline.of(Kind::Tool).next().unwrap().1;
    assert_eq!((&tool.end_is, tool.end_ns), (&Edge::Open, trace.timeline.end_ns));
    // The second request did finish, so it is on the path. Around it there is only the tool.
    assert_eq!(
        phases(&trace),
        [
            (Phase::Tools, 3000 + 2000),
            (Phase::Waiting, 100 + 1000),
            (Phase::Generation, 900 + 2000),
            (Phase::Runtime, 1000),
        ]
    );
    assert!(trace.notes.iter().any(|n| n.contains("nobody saw 1 pieces end")), "{:?}", trace.notes);
}

#[test]
fn whoever_is_cut_does_not_go_on() {
    let mut events = vec![
        prompt(),
        saw(500, Source::Cli, Body::SessionStarted(SessionStarted::default())),
        started(1000, Source::Cli, "toolu_1", "Bash"),
        saw(3000, Source::Harness, Body::Cut { planned: true }),
        llm("req_1", (6000, 8000), 500, [10, 20, 0, 0]),
        accepted(9000),
    ];
    let cut = Trace::of(&events);
    whole(&cut);
    let tool = |trace: &Trace| trace.timeline.of(Kind::Tool).next().map(|(_, tool)| (tool.end_ns, tool.end_is.clone()));
    let at = events[3].at.mono_ns;
    assert_eq!(tool(&cut), Some((at, Edge::Open)));
    assert!(phases(&cut).contains(&(Phase::Tools, 2000)), "{:?}", phases(&cut));
    // Without the cut nobody knows better than until the end.
    events.remove(3);
    let whole_run = Trace::of(&events);
    assert_eq!(tool(&whole_run), Some((whole_run.timeline.end_ns, Edge::Open)));
}

#[test]
fn a_run_that_was_stopped_with_agents_at_work_is_of_those_agents() {
    let events = vec![
        prompt(),
        llm("req_1", (1000, 2000), 500, [1, 10, 0, 0]),
        agent_started(2000, "a1"),
        llm("req_2", (2000, 9000), 1000, [1, 10, 0, 0]).agent("a1"),
        saw(9000, Source::Harness, Body::RunFinished { outcome: Outcome::TimedOut }),
    ];
    let trace = Trace::of(&events);
    whole(&trace);
    assert!(trace.path.segments.iter().any(|s| s.who == is("a1") && s.phase == Phase::Generation));
    estimated(&trace, "agents_peak", 1.0);
}

#[test]
fn the_order_of_the_lines_says_nothing() {
    let mut events = three_at_once();
    events.extend(alone_again());
    let forwards = Trace::of(&events);
    events.reverse();
    assert_eq!(forwards, Trace::of(&events));
}

#[test]
fn a_build_is_inside_of_the_shell_that_asked_for_it() {
    let events = vec![
        prompt(),
        llm("req_1", (0, 1000), 500, [1, 10, 0, 0]),
        tool("toolu_1", "Bash", (1000, 9000)),
        saw(1500, Source::Resources, Body::BuildQueued { ticket: 7, label: "cargo test".into() }),
        saw(
            3500,
            Source::Resources,
            Body::BuildStarted { ticket: 7, label: "cargo test".into(), cpus: 4, memory_bytes: 1 },
        ),
        saw(8500, Source::Resources, Body::BuildFinished { ticket: 7, label: "cargo test".into(), exit_code: Some(0) }),
        accepted(9000),
    ];
    let trace = Trace::of(&events);
    whole(&trace);
    measured(&trace, "queue_ms", 2000.0);
    measured(&trace, "phase_build_ms", 5000.0);
    measured(&trace, "phase_tools_ms", 3000.0);
    let build = trace.timeline.of(Kind::Build).next().unwrap().1;
    assert_eq!(trace.timeline.pieces[build.parent.unwrap()].kind, Kind::Tool);
}

#[test]
fn tokens_in_time_are_only_for_times_that_can_be_trusted() {
    // Ten tokens each 100 ms for two seconds, and then as many in one second.
    let run = |step: fn(u64) -> u64| {
        let mut events = vec![prompt(), saw(0, Source::Sim, Body::RequestStarted { model: None }).request("req_1")];
        let times = (0..20).map(|n| 1000 + n * 100).chain((0..20).map(|n| 3000 + n * 50));
        events.extend(times.map(|at| {
            let body = Body::StreamChunk { of: ChunkOf::Text, bytes: 40 };
            saw(step(at), Source::Sim, body).request("req_1")
        }));
        events.push(finished(4000, Source::Sim, "req_1", [5, 400, 0, 0]));
        events.push(accepted(4000));
        Trace::of(&events)
    };
    let good = run(|at| at);
    estimated(&good, "tps_peak_1s", 200.0);
    estimated(&good, "tps_peak_10s", 40.0);
    let total: f64 = good.series.tokens_per_s.value().unwrap().iter().sum::<f64>() * good.series.step_ms / 1000.0;
    assert!((total - 400.0).abs() < 1e-6, "{total}");
    // The same, when some buffer kept it all until the end of each second.
    unknown(&run(|at| at.div_ceil(1000) * 1000), "tps_peak_1s");
}

#[test]
fn the_same_question_by_two_agents() {
    let ask = |at, id: &str, print: &str| {
        let input = Sealed { bytes: 3, fingerprint: Some(print.into()), text: None };
        let body = Body::ToolStarted { tool: "Read".into(), mcp_server: None, input: Some(input) };
        [saw(at, Source::Hook, body).tool(id), ended(at + 10, Source::Hook, id, "Read")]
    };
    let mut events = vec![prompt(), accepted(1000)];
    events.extend(ask(100, "toolu_1", "aa").map(|e| e.agent("a1")));
    events.extend(ask(200, "toolu_2", "aa").map(|e| e.agent("a1")));
    events.extend(ask(300, "toolu_3", "aa").map(|e| e.agent("a2")));
    events.extend(ask(400, "toolu_4", "bb").map(|e| e.agent("a2")));
    measured(&Trace::of(&events), "duplicate_tools", 1.0);
}

#[test]
fn counters_say_what_was_added_or_what_there_is() {
    let count = |at, kind: &str, value: f64, delta: bool| {
        saw(
            at,
            Source::Otel,
            Body::Metric(Metric {
                name: "claude_code.token.usage".into(),
                unit: None,
                value,
                delta,
                attributes: [("type".to_owned(), json!(kind))].into(),
            }),
        )
    };
    let events = vec![
        prompt(),
        count(10, "output", 5.0, true),
        count(20, "output", 7.0, true),
        count(10, "input", 5.0, false),
        count(20, "input", 9.0, false),
        // Its program started again.
        count(30, "input", 2.0, false),
        accepted(100),
    ];
    let trace = Trace::of(&events);
    measured(&trace, "output_tokens", 12.0);
    measured(&trace, "input_tokens", 11.0);
}

#[test]
fn a_session_that_goes_on_says_its_total_each_time() {
    let end = |at, output, cost| {
        let body =
            SessionFinished { usage: Some(usage([1, output, 0, 0])), cost_usd: Some(cost), ..Default::default() };
        saw(at, Source::Cli, Body::SessionFinished(body)).session("s")
    };
    let trace = Trace::of(&[prompt(), end(100, 10, 0.1), end(200, 30, 0.3), end(300, 0, 0.0), accepted(400)]);
    measured(&trace, "cost_usd", 0.3);
}

#[test]
fn what_is_spent_after_the_last_word_of_a_session_is_not_free() {
    let request = |at, id: &str, output, cost| {
        let done = RequestFinished {
            usage: usage([10, output, 0, 0]),
            duration_ms: Some(50.0),
            cost_usd: Some(cost),
            ..Default::default()
        };
        saw(at, Source::Otel, Body::RequestFinished(done)).request(id).session("s")
    };
    let said = SessionFinished { usage: Some(usage([10, 20, 0, 0])), cost_usd: Some(0.2), ..Default::default() };
    let said = saw(200, Source::Cli, Body::SessionFinished(said)).session("s");
    let mut events = vec![prompt(), request(100, "req_1", 20, 0.2), said];
    let trace = Trace::of(&events);
    measured(&trace, "cost_usd", 0.2);
    measured(&trace, "output_tokens", 20.0);
    // It goes on, and its time is over before it says anything again.
    events.push(request(400, "req_2", 300, 1.5));
    events.push(saw(500, Source::Harness, Body::RunFinished { outcome: Outcome::TimedOut }));
    let trace = Trace::of(&events);
    estimated(&trace, "cost_usd", 1.7);
    estimated(&trace, "output_tokens", 320.0);
}

#[test]
fn a_process_is_not_an_agent() {
    let process = |at, pid, cpu| {
        let body =
            ProcessSample { label: "claude".into(), pid, processes: 9, rss_bytes: Some(cpu), ..Default::default() };
        saw(at, Source::Host, Body::ProcessSample(body))
    };
    let machine =
        |at, cpu| saw(at, Source::Host, Body::HostSample(HostSample { cpu: Some(cpu), ..Default::default() }));
    let mut events = alone();
    events.extend([process(100, 1, 50), process(200, 2, 70), machine(100, 0.2), machine(200, 0.4)]);
    let trace = Trace::of(&events);
    measured(&trace, "agents", 0.0);
    measured(&trace, "max_rss_bytes", 70.0);
    measured(&trace, "cpu_ratio", 0.3);
    assert_eq!(trace.series.host.len(), 2);
}

#[test]
fn the_processor_of_every_process_of_claude_code_is_added_up() {
    let look = |at, label: &str, pid, processes, cpu_ms| {
        let sample = ProcessSample { label: label.into(), pid, processes, cpu_ms, ..Default::default() };
        saw(at, Source::Host, Body::ProcessSample(sample))
    };
    // It was started twice, and what it has used only grows. The last look at each one came when nobody was there.
    let whole = [
        prompt(),
        look(100, "claude", 1, 3, Some(40.0)),
        look(200, "claude", 1, 0, Some(90.0)),
        look(300, "claude", 2, 1, Some(5.0)),
        look(400, "claude", 2, 0, Some(25.0)),
        look(400, "server", 3, 0, Some(1000.0)),
        accepted(500),
    ];
    measured(&Trace::of(&whole), "claude_cpu_ms", 115.0);
    // Without that last look, something is missing.
    let cut = [&whole[..4], &whole[5..]].concat();
    estimated(&Trace::of(&cut), "claude_cpu_ms", 95.0);
    // Of one of them nobody knows it, so nobody knows the sum. And a whole machine says nothing of Claude Code.
    let silent = [&whole[..], &[look(450, "claude", 4, 0, None)]].concat();
    unknown(&Trace::of(&silent), "claude_cpu_ms");
    let machine = saw(
        100,
        Source::Host,
        Body::HostSample(HostSample { cpu: Some(0.5), disk_waiting: Some(0.25), ..Default::default() }),
    );
    let trace = Trace::of(&[prompt(), machine, accepted(500)]);
    unknown(&trace, "claude_cpu_ms");
    measured(&trace, "disk_waiting_ratio", 0.25);
}

/// What the processes of one name are doing, below `branch`. Without a branch, it is Claude Code.
fn program(name: &str, branch: Option<&str>, processes: u32, cpu_ms: f64, rss: u64) -> ProgramSample {
    ProgramSample {
        name: Some(name.into()),
        own: branch.is_none(),
        branch: branch.map(Into::into),
        waited_by: None,
        processes,
        cpu_ms: Some(cpu_ms),
        rss_bytes: (rss > 0).then_some(rss),
    }
}

#[test]
fn each_kind_of_program_has_its_processor_and_its_memory() {
    let look = |at, processes, cpu_ms, programs: Vec<ProgramSample>| {
        let faults = Some(cpu_ms as u64 * 10);
        let sample = ProcessSample {
            label: "claude".into(),
            pid: 1,
            processes,
            cpu_ms: Some(cpu_ms),
            page_faults: faults,
            programs,
            ..Default::default()
        };
        saw(at, Source::Host, Body::ProcessSample(sample))
    };
    let unseen = |waited_by: &str, cpu_ms| ProgramSample {
        name: None,
        waited_by: Some(waited_by.into()),
        ..program("", Some("bash"), 0, cpu_ms, 0)
    };
    let mut events = vec![
        prompt(),
        look(
            100,
            3,
            60.0,
            vec![
                program("claude", None, 1, 50.0, 300),
                program("python3", Some("python3"), 1, 9.0, 40),
                program("bash", Some("bash"), 1, 1.0, 5),
            ],
        ),
        // The server has done nothing, so nobody says anything of it, and it is still there.
        look(
            200,
            6,
            160.0,
            vec![program("cargo", Some("bash"), 1, 10.0, 60), program("rustc", Some("bash"), 2, 90.0, 500)],
        ),
        look(300, 5, 190.0, vec![program("claude", None, 1, 60.0, 250), program("rustc", Some("bash"), 1, 110.0, 550)]),
        look(
            400,
            0,
            230.0,
            vec![
                program("claude", None, 0, 60.0, 0),
                program("python3", Some("python3"), 0, 9.0, 0),
                program("bash", Some("bash"), 0, 1.0, 0),
                program("cargo", Some("bash"), 0, 10.0, 0),
                program("rustc", Some("bash"), 0, 110.0, 0),
                unseen("rustc", 15.0),
                unseen("cargo", 25.0),
            ],
        ),
        accepted(500),
    ];
    let trace = Trace::of(&events);
    measured(&trace, "itself_cpu_ms", 60.0);
    measured(&trace, "itself_rss_bytes", 300.0);
    // A linker that nobody saw is of the compiler that waited for it. What Cargo waited for can be a test.
    estimated(&trace, "compilers_cpu_ms", 135.0);
    measured(&trace, "compilers_rss_bytes", 610.0);
    estimated(&trace, "mcp_cpu_ms", 9.0);
    estimated(&trace, "mcp_rss_bytes", 40.0);
    estimated(&trace, "others_cpu_ms", 26.0);
    estimated(&trace, "others_rss_bytes", 5.0);
    measured(&trace, "claude_cpu_ms", 230.0);
    measured(&trace, "page_faults", 2300.0);
    let first = &trace.programs[0];
    assert_eq!((first.name.as_deref(), first.kind), (Some("rustc"), ProgramKind::Compilers));
    assert_eq!((first.cpu_ms, first.max_rss_bytes, first.max_processes), (Some(110.0), Some(550), 2));

    // The telemetry tells of each server, and here of none. Of one of this machine it says so.
    let mut told = events.clone();
    for body in [
        Body::RequestStarted { model: None },
        Body::RequestFirstEvent,
        Body::ToolStarted { tool: "Bash".into(), mcp_server: None, input: None },
        Body::PermissionAsked { tool: "Bash".into() },
    ] {
        // These come from spans, that tell of no server when there is one.
        told.push(saw(60, Source::Otel, body));
        estimated(&Trace::of(&told), "mcp_cpu_ms", 9.0);
    }
    told.push(finished(65, Source::Otel, "req_1", [1, 1, 0, 0]));
    measured(&Trace::of(&told), "mcp_cpu_ms", 0.0);
    let connected = |transport: &str| {
        let (status, transport) = ("connected".to_owned(), Some(transport.to_owned()));
        saw(70, Source::Otel, Body::McpConnection { server: None, status, transport, duration_ms: None })
    };
    told.push(connected("http"));
    measured(&Trace::of(&told), "mcp_cpu_ms", 0.0);
    told.push(connected("stdio"));
    estimated(&Trace::of(&told), "mcp_cpu_ms", 9.0);

    // Claude Code says that it has no server, so whoever looked like one is something else.
    let session = SessionStarted { mcp_servers: Some(0), ..Default::default() };
    events.push(saw(50, Source::Cli, Body::SessionStarted(session)));
    let trace = Trace::of(&events);
    measured(&trace, "mcp_cpu_ms", 0.0);
    measured(&trace, "mcp_rss_bytes", 0.0);
    estimated(&trace, "others_cpu_ms", 35.0);

    // The samples of before say nothing of programs.
    for event in &mut events {
        if let Body::ProcessSample(sample) = &mut event.body {
            sample.programs.clear();
        }
    }
    let trace = Trace::of(&events);
    assert!(trace.programs.is_empty());
    measured(&trace, "claude_cpu_ms", 230.0);
    for name in ["itself_cpu_ms", "compilers_rss_bytes", "mcp_rss_bytes", "others_cpu_ms"] {
        assert!(format!("{:?}", trace.metrics[name]).contains("each program"), "{:?}", trace.metrics[name]);
    }
}

/// A run in which each of these looks was the only one to say something.
fn looked(looks: &[(u64, u32, Vec<ProgramSample>)]) -> Trace {
    let look = |(at, processes, programs): &(u64, u32, Vec<ProgramSample>)| {
        let (label, cpu_ms) = ("claude".to_owned(), Some(500.0));
        let (processes, programs) = (*processes, programs.clone());
        let sample = ProcessSample { label, pid: 1, processes, cpu_ms, programs, ..Default::default() };
        saw(*at, Source::Host, Body::ProcessSample(sample))
    };
    let session = SessionStarted { mcp_servers: Some(0), ..Default::default() };
    let around = [prompt(), saw(50, Source::Cli, Body::SessionStarted(session)), accepted(500)];
    Trace::of(&around.into_iter().chain(looks.iter().map(look)).collect::<Vec<_>>())
}

#[test]
fn programs_that_were_too_many_leave_a_doubt_in_each_kind() {
    let others = |processes, cpu_ms, rss| ProgramSample {
        own: false,
        ..program(lab_core::event::OTHER_PROGRAMS, None, processes, cpu_ms, rss)
    };
    let claude = || program("claude", None, 1, 50.0, 300);
    let rustc = || program("rustc", Some("bash"), 1, 20.0, 70);
    let trace = looked(&[(100, 3, vec![claude(), rustc(), others(1, 30.0, 40)]), (200, 0, vec![others(0, 30.0, 0)])]);
    estimated(&trace, "compilers_cpu_ms", 20.0);
    estimated(&trace, "compilers_rss_bytes", 70.0);
    estimated(&trace, "others_cpu_ms", 30.0);
    measured(&trace, "itself_cpu_ms", 50.0);
    // Without them, all of it was seen.
    let trace = looked(&[(100, 2, vec![claude(), rustc()]), (200, 0, vec![rustc()])]);
    measured(&trace, "compilers_cpu_ms", 20.0);
    measured(&trace, "compilers_rss_bytes", 70.0);
}

#[test]
fn who_started_claude_code_is_not_claude_code_before_it_came_either() {
    let apart = |processes, cpu_ms, rss| ProgramSample { own: false, ..program("node", None, processes, cpu_ms, rss) };
    let trace = looked(&[
        (100, 1, vec![program("node", None, 1, 40.0, 900)]),
        (200, 2, vec![program("node", None, 0, 0.0, 0), apart(1, 45.0, 800), program("claude", None, 1, 100.0, 300)]),
        (300, 0, vec![program("node", None, 0, 0.0, 0), apart(0, 45.0, 0), program("claude", None, 0, 100.0, 0)]),
    ]);
    measured(&trace, "itself_cpu_ms", 100.0);
    measured(&trace, "itself_rss_bytes", 300.0);
    measured(&trace, "others_cpu_ms", 45.0);
    measured(&trace, "others_rss_bytes", 900.0);
    let kinds: Vec<_> = trace.programs.iter().map(|one| (one.name.as_deref().unwrap(), one.kind)).collect();
    assert_eq!(kinds, [("claude", ProgramKind::Itself), ("node", ProgramKind::Others)]);
}

#[test]
fn the_kinds_of_core_and_the_compressed_memory_are_there_if_the_machine_says_them() {
    let machine = |at, cores: [Option<f64>; 2], memory_compressed_bytes| {
        let [cpu_performance, cpu_efficiency] = cores;
        let sample = HostSample { cpu_performance, cpu_efficiency, memory_compressed_bytes, ..Default::default() };
        saw(at, Source::Host, Body::HostSample(sample))
    };
    let looks = [machine(100, [Some(0.5), Some(0.1)], Some(70)), machine(200, [Some(1.0), Some(0.3)], Some(50))];
    let trace = Trace::of(&[&[prompt()], &looks[..], &[accepted(500)]].concat());
    measured(&trace, "cpu_performance_ratio", 0.75);
    measured(&trace, "cpu_efficiency_ratio", 0.2);
    measured(&trace, "memory_compressed_bytes", 70.0);
    let silent = Trace::of(&[prompt(), machine(100, [None, None], None), accepted(500)]);
    for name in ["cpu_performance_ratio", "cpu_efficiency_ratio", "memory_compressed_bytes"] {
        assert!(format!("{:?}", silent.metrics[name]).contains("this machine does not"), "{:?}", silent.metrics[name]);
    }
}

#[test]
fn a_moment_of_pressure_or_heat_is_seen_and_has_its_share_of_the_time() {
    use lab_core::event::{Pressure, Thermal};
    let machine = |at, memory_pressure, thermal, temperature_c| {
        let sample = HostSample { memory_pressure, thermal, temperature_c, ..Default::default() };
        saw(at, Source::Host, Body::HostSample(sample))
    };
    let (normal, critical) = (Some(Pressure::Normal), Some(Pressure::Critical));
    let trace = Trace::of(&[
        prompt(),
        machine(100, normal, None, Some(50.0)),
        machine(200, critical, None, Some(91.5)),
        machine(250, normal, Some(Thermal::Fair), Some(70.0)),
        machine(400, normal, Some(Thermal::Nominal), None),
        accepted(500),
    ]);
    // 50 ms of the 400 in which somebody looked, and 150 ms of the 250 in which somebody said how hot it was.
    measured(&trace, "memory_pressure_worst", 2.0);
    measured(&trace, "memory_pressure_ratio", 0.125);
    measured(&trace, "thermal_worst", 1.0);
    measured(&trace, "thermal_ratio", 0.6);
    measured(&trace, "temperature_c", 91.5);
    // Both are in the same step of the series, and the good one does not hide the bad one.
    let step = &trace.series.host[1];
    assert_eq!((step.at_ms, step.memory_pressure, step.temperature_c), (250.0, critical, Some(70.0)));

    let silent = Trace::of(&[prompt(), machine(100, None, None, None), accepted(500)]);
    for name in ["memory_pressure_worst", "memory_pressure_ratio", "thermal_worst", "thermal_ratio", "temperature_c"] {
        assert!(format!("{:?}", silent.metrics[name]).contains("this machine does not"), "{:?}", silent.metrics[name]);
        unknown(&Trace::of(&[prompt(), accepted(500)]), name);
    }
}

#[test]
fn a_native_agent_works_in_the_session_of_another_one() {
    use lab_trace::Runs;
    let native = [agent_started(100, "in"), started(150, Source::Hook, "toolu_i", "Read").agent("in")];
    let apart = [agent_started(100, "out"), started(150, Source::Hook, "toolu_o", "Read").agent("out")];
    let mut events = vec![prompt(), started(50, Source::Hook, "toolu_m", "Bash").session("lead")];
    events.extend(native.into_iter().map(|event| event.session("lead")));
    events.extend(apart.into_iter().map(|event| event.session("other")));
    events.push(accepted(1000));
    let trace = Trace::of(&events);
    let runs: Vec<_> = trace.agents.iter().map(|agent| (agent.who.clone(), agent.runs)).collect();
    assert_eq!(runs.len(), 3);
    for expected in [(Who::Main, Runs::Process), (is("in"), Runs::Native), (is("out"), Runs::Process)] {
        assert!(runs.contains(&expected), "{expected:?} is not in {runs:?}");
    }
}

#[test]
fn nothing_at_all_is_not_a_run_of_zeros() {
    let trace = Trace::of(&[]);
    whole(&trace);
    for (name, value) in &trace.metrics {
        if name.starts_with("phase_") {
            continue;
        }
        assert_eq!(value.value(), None, "{name}");
    }
}

#[test]
fn a_dashboard_gets_a_lane_for_each_agent_and_no_more_than_it_asks_for() {
    let trace = Trace::of(&three_at_once());
    let view = trace.view(1000);
    assert_eq!(view.lanes.len(), 4);
    assert_eq!((view.lanes[0].who.clone(), view.left_out), (Who::Main, 0));
    assert_eq!(view.length_ms, 33_000.0);
    assert_eq!(view.phases_ms.values().sum::<f64>(), 33_000.0);
    assert_eq!(view.path.last().map(|s| s.end_ms), Some(33_000.0));
    assert_eq!(view.series.agents.len(), 33);
    assert_eq!(view.series.agents[5], 3.0);
    let less = trace.view(2);
    assert_eq!(less.lanes.iter().map(|l| l.pieces.len()).sum::<usize>(), 2);
    assert!(less.left_out > 0);
    let text = serde_json::to_string(&view).unwrap();
    assert_eq!(serde_json::from_str::<lab_trace::View>(&text).unwrap(), view);
}

#[test]
fn the_busiest_minute_is_what_a_limit_would_see() {
    let mut events = vec![prompt()];
    // One request each 10 s for two minutes, and five more at the beginning of the second minute.
    let all = (0..12).map(|n| n * 10_000).chain((0..5).map(|n| 60_000 + n * 100));
    for (n, at) in all.enumerate() {
        events.push(llm(&format!("req_{n}"), (at, at + 1000), 200, [100, 30, 9000, 50]));
    }
    let limit = |at, used| {
        let limit = Body::RateLimit { limit: Some("five_hour".into()), status: None, used, resets_at: None };
        saw(at, Source::Cli, limit)
    };
    events.extend([limit(100, Some(0.4)), limit(200, None), limit(300, Some(0.55)), limit(400, Some(0.1))]);
    events.push(accepted(130_000));
    let trace = Trace::of(&events);
    // Six of those that come each 10 s, and the five. What the cache had does not count as brought.
    measured(&trace, "rpm_peak", 11.0);
    measured(&trace, "itpm_peak", 11.0 * 150.0);
    measured(&trace, "otpm_peak", 11.0 * 30.0);
    measured(&trace, "limit_used_ratio", 0.55);
    unknown(&Trace::of(&[prompt(), accepted(10)]), "limit_used_ratio");
}

#[test]
fn a_call_that_two_saw_is_one_and_one_that_launches_an_agent_counts() {
    let over = |at, source, id: &str, name: &str, ok| {
        let body = Body::ToolFinished { tool: name.into(), ok, duration_ms: None, output: None, exit_code: None };
        saw(at, source, body).tool(id)
    };
    let mut events = vec![
        prompt(),
        started(100, Source::Cli, "toolu_a", "Agent"),
        started(101, Source::Hook, "toolu_a", "Agent"),
        agent_started(110, "a1"),
        // The same call in the stream and in a hook, and it failed.
        started(200, Source::Cli, "toolu_1", "Bash").agent("a1"),
        started(204, Source::Hook, "toolu_1", "Bash").agent("a1"),
        over(300, Source::Hook, "toolu_1", "Bash", Some(false)).agent("a1"),
        over(305, Source::Cli, "toolu_1", "Bash", Some(false)).agent("a1"),
        started(400, Source::Cli, "toolu_2", "Read").agent("a1"),
        over(450, Source::Cli, "toolu_2", "Read", Some(true)).agent("a1"),
        agent_ended(500, "a1"),
        over(510, Source::Cli, "toolu_a", "Agent", Some(true)),
        accepted(2000),
    ];
    let trace = Trace::of(&events);
    measured(&trace, "tool_calls", 3.0);
    measured(&trace, "tool_errors", 1.0);
    // Each agent has its own, and together they are all.
    assert_eq!(trace.agents.iter().map(|agent| agent.tools).collect::<Vec<_>>(), [1, 2]);

    // Nobody saw how one more ended.
    events.push(started(600, Source::Cli, "toolu_3", "Bash"));
    let trace = Trace::of(&events);
    measured(&trace, "tool_calls", 4.0);
    estimated(&trace, "tool_errors", 1.0);
    // And if nobody saw how any did, nobody knows how many failed.
    let trace = Trace::of(&[prompt(), started(600, Source::Cli, "toolu_3", "Bash"), accepted(2000)]);
    measured(&trace, "tool_calls", 1.0);
    unknown(&trace, "tool_errors");
}

#[test]
fn no_calls_is_a_zero_only_if_somebody_would_have_seen_them() {
    let who_looks = |source| Trace::of(&[prompt(), finished(500, source, "req_1", [10, 5, 0, 0]), accepted(1000)]);
    for name in ["tool_calls", "tool_errors"] {
        // The provider only sees requests.
        unknown(&who_looks(Source::Sim), name);
        measured(&who_looks(Source::Cli), name, 0.0);
    }
}

/// Somebody decides about the use of a tool, as this source calls it.
fn decided(at: u64, source: Source, id: &str, allowed: bool, by: Option<&str>) -> Event {
    let by = by.map(str::to_owned);
    saw(at, source, Body::PermissionAnswered { tool: "Bash".into(), allowed, by, waited_ms: None }).tool(id)
}

#[test]
fn who_was_asked_and_who_denied_it() {
    use Source::{Cli, Otel};
    let said = [
        // By the mode, and so nobody was asked.
        ("t-1", true, vec![(Cli, Some("mode")), (Otel, Some("config"))]),
        ("t-2", true, vec![(Otel, Some("classifier"))]),
        ("t-3", true, vec![(Otel, Some("user_temporary"))]),
        ("t-4", false, vec![(Cli, Some("rule")), (Cli, Some("config")), (Otel, Some("config"))]),
        ("t-5", false, vec![(Otel, Some("hook"))]),
        ("t-6", false, vec![(Otel, Some("user_reject"))]),
        // The stream gives no reason when nobody was there to say yes.
        ("t-7", false, vec![(Cli, None), (Cli, Some("config")), (Otel, Some("config"))]),
        ("t-8", false, vec![(Otel, Some("classifier"))]),
    ];
    let mut events = vec![prompt()];
    for (n, (id, allowed, by)) in said.into_iter().enumerate() {
        let at = 5_000 * (n as u64 + 1);
        events.push(started(at, Cli, id, "Bash"));
        events.extend(by.into_iter().map(|(source, by)| decided(at + 10, source, id, allowed, by)));
        events.push(ended(at + 20, Cli, id, "Bash"));
    }
    events.push(accepted(60_000));
    let trace = Trace::of(&events);
    for (name, times) in [
        ("tool_calls", 8.0),
        ("permissions_asked", 6.0),
        ("permissions_denied", 5.0),
        ("denied_by_person", 1.0),
        ("denied_by_hook", 1.0),
        ("denied_by_classifier", 1.0),
        ("denied_by_rule", 1.0),
        ("denied_by_nobody", 1.0),
    ] {
        measured(&trace, name, times);
    }

    // The telemetry alone does not say whether a rule denied it or nobody was there.
    let alone = [prompt(), started(10, Cli, "t", "Bash"), decided(20, Otel, "t", false, Some("config")), accepted(100)];
    let trace = Trace::of(&alone);
    measured(&trace, "permissions_denied", 1.0);
    measured(&trace, "denied_by_hook", 0.0);
    for name in ["permissions_asked", "denied_by_rule", "denied_by_nobody"] {
        estimated(&trace, name, 0.0);
    }
}

#[test]
fn a_question_is_of_the_call_that_had_to_be_asked() {
    use Source::{Cli, Hook};
    // Two calls at once. A rule denies the second one, and the hook does not say about which one it was asked.
    let trace = Trace::of(&[
        prompt(),
        started(100, Cli, "t-1", "Bash"),
        started(180, Cli, "t-2", "Bash"),
        decided(200, Cli, "t-1", false, None),
        ended(201, Cli, "t-1", "Bash"),
        saw(205, Hook, Body::PermissionAsked { tool: "Bash".into() }),
        decided(210, Cli, "t-2", false, Some("subcommandResults")),
        ended(211, Cli, "t-2", "Bash"),
        accepted(1000),
    ]);
    estimated(&trace, "permissions_asked", 1.0);
    measured(&trace, "permissions_denied", 2.0);
}

#[test]
fn nobody_was_asked_is_a_zero_only_if_somebody_would_have_seen_it() {
    let names = ["permissions_asked", "permissions_denied", "denied_by_nobody", "hooks_run", "hooks_blocked"];
    let who_looks = |source| Trace::of(&[prompt(), finished(500, source, "req_1", [10, 5, 0, 0]), accepted(1000)]);
    for name in names {
        unknown(&who_looks(Source::Sim), name);
        measured(&who_looks(Source::Otel), name, 0.0);
    }
    // The stream shows the hooks of the beginning and not those of a tool.
    unknown(&who_looks(Source::Cli), "hooks_run");
    // There was a call, and nobody says who allowed it.
    let calls = [prompt(), started(10, Source::Cli, "t", "Bash"), ended(20, Source::Cli, "t", "Bash"), accepted(100)];
    unknown(&Trace::of(&calls), "permissions_asked");
}

#[test]
fn a_hook_that_fails_is_not_one_that_stops_something() {
    let hook = |at, source, end: Option<(bool, bool)>| {
        let (hook_event, name) = ("PreToolUse".to_owned(), None);
        saw(
            at,
            source,
            match end {
                None => Body::HookStarted { hook_event, name },
                Some((ok, blocked)) => {
                    Body::HookFinished { hook_event, name, duration_ms: None, ok: Some(ok), blocked: Some(blocked) }
                }
            },
        )
    };
    let mut events = vec![prompt(), hook(5, Source::Cli, None), hook(6, Source::Cli, Some((true, false)))];
    for (n, end) in [(true, false), (false, false), (false, true)].into_iter().enumerate() {
        let at = 5_000 * (n as u64 + 1);
        events.extend([hook(at, Source::Otel, None), hook(at + 10, Source::Otel, Some(end))]);
    }
    events.push(accepted(60_000));
    let trace = Trace::of(&events);
    // What the stream shows too is not counted again.
    for (name, times) in [("hooks_run", 3.0), ("hooks_failed", 1.0), ("hooks_blocked", 1.0)] {
        measured(&trace, name, times);
    }
    // One that decides about a permission never says that it has ended.
    events.push(hook(50_000, Source::Otel, None));
    let trace = Trace::of(&events);
    measured(&trace, "hooks_run", 4.0);
    estimated(&trace, "hooks_failed", 1.0);
}

#[test]
fn how_long_tools_take_does_not_count_agents() {
    let mut events = vec![prompt(), tool("toolu_a", "Agent", (0, 90_000)), tool("toolu_s", "Skill", (95_000, 95_105))];
    events.extend((0..20).map(|n| tool(&format!("toolu_{n}"), "Read", (n * 1000, n * 1000 + 10 * (n + 1)))));
    events.push(accepted(100_000));
    let trace = Trace::of(&events);
    measured(&trace, "tool_ms_p50", 105.0);
    measured(&trace, "skills_used", 1.0);
    measured(&trace, "team_messages", 0.0);
    measured(&trace, "tool_calls", 22.0);
    let p95 = *trace.metrics["tool_ms_p95"].measured().unwrap();
    assert!((190.0..=200.0).contains(&p95), "{p95}");
    // With twenty there is nothing beyond it.
    unknown(&trace, "tool_ms_p99");
}

#[test]
fn reasoning_is_counted_apart_only_if_somebody_does() {
    let end = |thinking| {
        let body =
            SessionFinished { usage: Some(usage([1, 100, 0, 0])), thinking_tokens: thinking, ..Default::default() };
        Trace::of(&[prompt(), saw(100, Source::Cli, Body::SessionFinished(body)).session("s"), accepted(200)])
    };
    measured(&end(Some(40)), "thinking_tokens", 40.0);
    unknown(&end(None), "thinking_tokens");
}

#[test]
fn a_command_says_what_it_ended_with_or_why_nobody_knows() {
    let failed = |source, code| {
        let exit_code = Some(Observed::estimated(code, "its words"));
        let body =
            Body::ToolFinished { tool: "Bash".into(), ok: Some(false), duration_ms: None, output: None, exit_code };
        saw(2000, source, body).tool("t-1")
    };
    let queue = |at, body| saw(at, Source::Resources, body);
    let label = || "cargo build".to_owned();
    let trace = Trace::of(&[
        prompt(),
        started(1000, Source::Cli, "t-1", "Bash"),
        failed(Source::Cli, 3),
        started(3000, Source::Cli, "t-2", "Bash"),
        ended(4000, Source::Cli, "t-2", "Bash"),
        started(4500, Source::Cli, "t-3", "Read"),
        ended(4600, Source::Cli, "t-3", "Read"),
        queue(5000, Body::BuildQueued { ticket: 1, label: label() }),
        queue(5100, Body::BuildStarted { ticket: 1, label: label(), cpus: 1, memory_bytes: 0 }),
        queue(6000, Body::BuildFinished { ticket: 1, label: label(), exit_code: Some(101) }),
        saw(7000, Source::Harness, Body::CheckStarted { check: "tests".into() }),
        saw(8000, Source::Harness, Body::CheckFinished { check: "tests".into(), passed: false, exit_code: None }),
        accepted(9000),
    ]);
    let of = |kind, n: usize| trace.timeline.of(kind).nth(n).unwrap().1.exit_code.clone();
    let failed = of(Kind::Tool, 0).unwrap();
    assert_eq!((failed.value(), failed.measured()), (Some(&3), None));
    let Some(Observed::Unknown(why)) = of(Kind::Tool, 1) else { panic!("somebody knows it") };
    assert!(why.contains("only when a command fails"), "{why}");
    assert_eq!(of(Kind::Tool, 2), None);
    assert_eq!(of(Kind::Queue, 0), None);
    assert_eq!(of(Kind::Build, 0), Some(Observed::Known(101)));
    assert!(matches!(of(Kind::Check, 0), Some(Observed::Unknown(_))));
    let drawn = trace.view(100);
    let codes = drawn.lanes.iter().flat_map(|lane| &lane.pieces).filter(|piece| piece.exit_code.is_some()).count();
    assert_eq!(codes, 4);
    // What was written before there was a return code is still read.
    let old = r#"{"v":1,"mono_ns":1,"utc":"2026-12-24T00:00:00Z","source":"cli","kind":"tool_finished","tool":"Bash","ok":false,"duration_ms":null,"output":null}"#;
    let old: Event = serde_json::from_str(old).unwrap();
    assert!(matches!(old.body, Body::ToolFinished { exit_code: None, .. }));
}
