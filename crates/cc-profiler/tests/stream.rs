//! The streams that the real Claude Code printed against `cc-sim`, read again.

use cc_profiler::stream::{Parser, Seen, Time};
use lab_core::clock::ManualClock;
use lab_core::event::{Body, ChunkOf, Event, Usage};
use lab_core::private::Sealer;
use lab_core::{Clock, Stamp};
use proptest::prelude::*;
use std::collections::BTreeMap;

const AGENTS: &str = include_str!("data/stream.jsonl");
const RETRIES: &str = include_str!("data/retries.jsonl");
/// Lines of several runs, of what seldom happens. Results without what is long and says nothing here.
const SELDOM: &str = include_str!("data/seldom.jsonl");

fn read(text: &str) -> (Vec<Event>, Seen) {
    let mut parser = Parser::new(Time::Saved, Some(Sealer::new([3; 32])));
    let heard = ManualClock::new().now();
    let mut events: Vec<_> = text.lines().flat_map(|line| parser.line(line.as_bytes(), heard)).collect();
    events.extend(parser.finish());
    (events, parser.seen().clone())
}

fn ms(from: Stamp, to: Stamp) -> f64 {
    to.since(from).as_secs_f64() * 1000.0
}

#[test]
fn an_answer_in_blocks_is_as_large_as_its_text() {
    let line = r#"{"type":"user","session_id":"s","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t","content":[{"type":"text","text":"{\"a\": 1}"}]}]}}"#;
    let (events, _) = read(line);
    let size = |event: &Event| match &event.body {
        Body::ToolFinished { output, .. } => output.as_ref().map(|output| output.bytes),
        _ => None,
    };
    assert_eq!(events.iter().filter_map(size).collect::<Vec<_>>(), [8], "{events:?}");
}

#[test]
fn three_agents_at_once() {
    let (events, seen) = read(AGENTS);
    assert_eq!((seen.broken, &seen.unknown), (0, &BTreeMap::new()));
    assert_eq!((seen.version.as_deref(), seen.model.as_deref()), (Some("2.1.358"), Some("claude-opus-5-6")));
    assert!(seen.pieces && !seen.fast);
    let first = events.iter().find_map(|event| match &event.body {
        Body::SessionStarted(session) => Some(session),
        _ => None,
    });
    let first = first.unwrap();
    assert_eq!(first.tools, Some(first.tool_names.len() as u64));
    assert!(["Bash", "Read", "Write"].iter().all(|tool| first.tool_names.iter().any(|name| name == tool)));
    // One for the prompt, and one for each agent that ended meanwhile.
    assert_eq!(seen.turns.iter().map(|turn| turn.notification).collect::<Vec<_>>(), [false, true, true, true]);

    let mut started = BTreeMap::new();
    let mut lives = Vec::new();
    for event in &events {
        match &event.body {
            Body::AgentStarted { background, agent_type } => {
                assert_eq!((*background, agent_type.as_deref()), (Some(true), Some("general-purpose")));
                assert!(event.tool_call_id.is_some());
                started.insert(event.agent_id.clone().unwrap(), event.at);
            }
            Body::AgentFinished { ok, duration_ms, tool_uses, .. } => {
                assert_eq!((*ok, *tool_uses), (Some(true), Some(1)));
                let life = ms(started[event.agent_id.as_ref().unwrap()], event.at);
                assert!((life - duration_ms.unwrap()).abs() < 20.0, "{life} {duration_ms:?}");
                lives.push(life);
            }
            _ => {}
        }
    }
    assert_eq!((started.len(), lives.len()), (3, 3));

    let tools: Vec<_> = events
        .iter()
        .filter_map(|event| match &event.body {
            Body::ToolStarted { tool, .. } => Some((tool.as_str(), event.agent_id.is_some())),
            _ => None,
        })
        .collect();
    assert_eq!(tools.iter().filter(|(tool, agent)| *tool == "Bash" && *agent).count(), 3);
    assert_eq!(tools.iter().filter(|(tool, agent)| *tool == "Agent" && !agent).count(), 3);
    assert_eq!(tools.len(), 8);
    assert_eq!(
        events.iter().filter(|event| matches!(event.body, Body::ToolFinished { ok: Some(true), .. })).count(),
        8
    );
}

#[test]
fn the_requests_of_the_main_agent_are_whole() {
    let (events, _) = read(AGENTS);
    let mut usage = Usage::default();
    let mut requests = 0;
    for event in &events {
        if let Body::RequestFinished(finished) = &event.body {
            let id = event.request_id.clone().expect("the name of the request came with its first block");
            let of = |is: fn(&Body) -> bool| {
                events.iter().find(|other| other.request_id.as_ref() == Some(&id) && is(&other.body)).unwrap().at
            };
            let begin = of(|body| matches!(body, Body::RequestStarted { .. }));
            let first = of(|body| matches!(body, Body::RequestFirstEvent));
            assert!(begin.mono_ns <= first.mono_ns && first.mono_ns <= event.at.mono_ns);
            usage += finished.usage;
            requests += 1;
        }
    }
    assert_eq!(requests, 5);
    // What `result.usage` adds up to for the main agent, which is the real count and not the placeholder.
    assert_eq!(usage, Usage { input: 390, output: 144, cache_read: 21200, cache_write: 5500 });
    let last = events.iter().rev().find_map(|event| match &event.body {
        Body::SessionFinished(session) => Some(session),
        _ => None,
    });
    let total = last.unwrap().usage.unwrap();
    assert_eq!(total, Usage { input: 540, output: 309, cache_read: 27200, cache_write: 11500 });
    // It counts the reasoning apart, and there was none.
    assert_eq!(last.unwrap().thinking_tokens, Some(0));
    assert!((last.unwrap().cost_usd.unwrap() - 0.07128).abs() < 1e-9);
    let pieces = events.iter().filter(|event| matches!(event.body, Body::StreamChunk { of: ChunkOf::ToolInput, .. }));
    assert_eq!(pieces.count(), 28);
}

#[test]
fn what_is_tried_again() {
    let (events, _) = read(RETRIES);
    let kinds: Vec<_> = events
        .iter()
        .filter_map(|event| match &event.body {
            Body::RequestStarted { .. } => Some("begins".to_owned()),
            Body::RequestFirstEvent => Some("comes".to_owned()),
            Body::RequestFailed(failed) => {
                Some(format!("fails {:?} {} {}", failed.status, failed.attempt.unwrap(), failed.last))
            }
            Body::RequestFinished(finished) => Some(format!("ends {}", finished.usage.output)),
            _ => None,
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "begins",
            "fails Some(529) 1 false",
            "begins",
            "fails Some(429) 2 false",
            "begins",
            "comes",
            "fails None 3 false",
            "begins",
            "comes",
            "ends 3",
        ]
    );
}

#[test]
fn what_seldom_happens() {
    let (events, seen) = read(SELDOM);
    assert_eq!((seen.broken, &seen.unknown), (0, &BTreeMap::new()));
    let of =
        |pick: fn(&Body) -> Option<String>| events.iter().filter_map(|event| pick(&event.body)).collect::<Vec<_>>();
    let summaries = of(|body| match body {
        Body::CompactionFinished { trigger, tokens_before, tokens_after, duration_ms, ok } => {
            Some(format!("{trigger:?} {tokens_before:?} {tokens_after:?} {duration_ms:?} {ok:?}"))
        }
        _ => None,
    });
    let failed = "None None None None Some(false)";
    assert_eq!(summaries, [r#"Some("auto") Some(96021) Some(2669) Some(464.0) Some(true)"#, failed]);
    let limits = of(|body| match body {
        Body::RateLimit { limit, status, used, .. } => {
            Some(format!("{} {} {}", limit.as_ref()?, status.as_ref()?, used.unwrap()))
        }
        _ => None,
    });
    let (full, week) = ("five_hour rejected 1", "seven_day allowed 0.42");
    assert_eq!(limits, ["five_hour allowed_warning 0.91", week, full, week, full, week]);
    // Of an answer that the model refused, or without room for its end, no request failed.
    let failures = of(|body| match body {
        Body::RequestFailed(failed) => Some(format!("{} {:?}", failed.error.as_ref()?, failed.status)),
        _ => None,
    });
    assert_eq!(failures, ["rate_limit Some(429)", "server_error Some(529)"]);
    let ends: Vec<_> = seen.turns.iter().map(|turn| (turn.ok, turn.reason.as_deref().unwrap())).collect();
    let reasons = [
        "api_error: usage_limit_reached (429)",
        "api_error: server_error (529)",
        "api_error: refusal",
        "api_error: max_output_tokens",
    ];
    assert_eq!(ends, reasons.map(|reason| (false, reason)));
    let notes = of(|body| match body {
        Body::Note { text } => Some(text.clone()),
        _ => None,
    });
    assert_eq!(notes, ["claude-opus-5-6 refused, and claude-opus-4-8 goes on in its place"]);
}

#[test]
fn nothing_private_is_in_the_events() {
    for text in [AGENTS, RETRIES, SELDOM] {
        let written = serde_json::to_string(&read(text).0).unwrap();
        for private in ["hello from", "PART-", "/tmp", "Look at", "wc -c", "Three agents", "Here it is"] {
            assert!(!written.contains(private), "{private}");
        }
    }
}

#[test]
fn the_names_of_the_tools_are_bounded() {
    let mut tools: Vec<_> = (0..600).map(|at| format!("mcp__many__t{at}")).collect();
    tools.splice(0..0, ["Read".to_owned(), "x".repeat(129), String::new()]);
    let line =
        serde_json::json!({"type": "system", "subtype": "init", "claude_code_version": "2.1.358", "tools": tools});
    let (events, _) = read(&line.to_string());
    let Some(Body::SessionStarted(session)) = events.first().map(|event| &event.body) else { panic!("{events:?}") };
    assert_eq!((session.tools, session.tool_names.len()), (Some(603), 512));
    assert_eq!(session.tool_names[..2], ["Read", "mcp__many__t0"]);
    // One that was written before there were names is still read, and says none.
    let old: Body = serde_json::from_str(r#"{"kind": "session_started", "tools": 3}"#).unwrap();
    assert!(matches!(old, Body::SessionStarted(session) if session.tools == Some(3) && session.tool_names.is_empty()));
}

#[test]
fn a_session_says_which_plugins_somebody_gave_it() {
    let started = |more: &str| {
        let line =
            format!(r#"{{"type": "system", "subtype": "init", "claude_code_version": "2.1.358", "tools": []{more}}}"#);
        let (events, _) = read(&line);
        match events.into_iter().next().map(|event| event.body) {
            Some(Body::SessionStarted(session)) => (session.plugins, session.plugin_names, session.plugin_errors),
            other => panic!("{other:?}"),
        }
    };
    let built = r#"{"name": "built", "path": "builtin", "source": "built@builtin"}"#;
    let ours = r#"{"name": "tidy", "path": "/somewhere/tidy", "source": "tidy@inline"}"#;
    let both = format!(r#", "plugins": [{built}, {ours}], "plugin_errors": [{{"plugin": "tidy", "type": "x"}}]"#);
    assert_eq!(started(&both), (Some(2), Some(vec!["tidy".to_owned()]), Some(1)));
    assert_eq!(started(&format!(r#", "plugins": [{built}]"#)), (Some(1), Some(Vec::new()), None));
    // Not saying it is not the same as having none, and neither is saying it badly.
    assert_eq!(started(""), (None, None, None));
    assert_eq!(started(r#", "plugins": [{"path": "/x"}]"#), (Some(1), None, None));
}

#[test]
fn an_agent_that_somebody_waited_for_ends_with_its_tool() {
    let text = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Agent","input":{}}]}}
{"type":"system","subtype":"task_started","task_id":"a1","tool_use_id":"t1","task_type":"local_agent"}
{"type":"assistant","parent_tool_use_id":"t1","message":{"content":[{"type":"tool_use","id":"t2","name":"Read","input":{}}]}}
{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"x"}]},"tool_use_result":{"status":"completed","agentId":"a1","totalDurationMs":7,"totalTokens":9,"totalToolUseCount":1}}"#;
    let (events, _) = read(text);
    let ended = events.last().unwrap();
    assert_eq!(ended.agent_id, Some("a1".into()));
    assert!(matches!(ended.body, Body::AgentFinished { ok: Some(true), duration_ms: Some(7.0), tokens: Some(9), .. }));
    let read = events.iter().find(|event| event.tool_call_id == Some("t2".into())).unwrap();
    assert_eq!(read.agent_id, Some("a1".into()));
    assert!(!events.iter().any(|event| matches!(event.body, Body::RequestStarted { .. })));
}

#[test]
fn what_it_does_not_know_is_counted() {
    let (events, seen) =
        read("{\"type\":\"telepathy\"}\nnot json\n\n[1]\n{\"type\":\"system\",\"subtype\":\"dream\"}\n");
    assert_eq!((events.len(), seen.lines, seen.broken), (0, 3, 1));
    assert_eq!(seen.unknown.keys().map(String::as_str).collect::<Vec<_>>(), ["?", "system/dream", "telepathy"]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(60))]
    #[test]
    fn a_stream_with_holes_is_no_disaster(gone in proptest::collection::vec(any::<bool>(), 200), cut in 0usize..400) {
        let lines = AGENTS.lines().zip(gone.iter().cycle()).filter(|(_, gone)| !**gone);
        let text = lines.map(|(line, _)| line).collect::<Vec<_>>().join("\n");
        let end = (0..=text.len() - cut.min(text.len())).rev().find(|at| text.is_char_boundary(*at)).unwrap_or(0);
        let (events, _) = read(&text[..end]);
        for event in events {
            let line = serde_json::to_string(&event).unwrap();
            prop_assert_eq!(serde_json::from_str::<Event>(&line).unwrap(), event);
        }
    }
}
