//! Writes the events of a run by hand. Times are milliseconds from the prompt.
#![allow(dead_code, reason = "each file of tests uses a part")]

use lab_core::Observed;
use lab_core::clock::{Clock, ManualClock};
use lab_core::event::{Body, Event, RequestFinished, Source, Span, Usage};
use lab_core::run::Outcome;
use lab_trace::{Phase, Trace};
use serde_json::{Value, json};
use std::time::Duration;

/// Something that `source` saw then.
pub fn saw(at: u64, source: Source, body: Body) -> Event {
    Event::new(ManualClock::new().now().plus(Duration::from_millis(at)), source, body)
}

/// Names for an event, one after another.
pub trait Named: Sized {
    fn agent(self, id: &str) -> Self;
    fn request(self, id: &str) -> Self;
    fn tool(self, id: &str) -> Self;
    fn session(self, id: &str) -> Self;
}

impl Named for Event {
    fn agent(mut self, id: &str) -> Self {
        self.agent_id = Some(id.into());
        self
    }
    fn request(mut self, id: &str) -> Self {
        self.request_id = Some(id.into());
        self
    }
    fn tool(mut self, id: &str) -> Self {
        self.tool_call_id = Some(id.into());
        self
    }
    fn session(mut self, id: &str) -> Self {
        self.session_id = Some(id.into());
        self
    }
}

/// A span of the telemetry, by its name without `claude_code.`, with its own name, what it is in, and what it says.
pub fn span(name: &str, id: &str, above: Option<&str>, (from, to): (u64, u64), says: Value) -> Event {
    let Value::Object(says) = says else { panic!("what a span says is an object") };
    saw(
        from,
        Source::Otel,
        Body::Span(Span {
            name: format!("claude_code.{name}"),
            trace_id: "trace".into(),
            span_id: id.into(),
            parent_span_id: above.map(str::to_owned),
            duration_ns: (to - from) * 1_000_000,
            failed: false,
            attributes: says.into_iter().collect(),
        }),
    )
}

/// A request in a span: when, how long until its first event, and its tokens (input, written, read, kept).
pub fn llm(id: &str, when: (u64, u64), first: u64, tokens: [u64; 4]) -> Event {
    let [input, output, read, write] = tokens;
    span(
        "llm_request",
        &format!("s-{id}"),
        None,
        when,
        json!({
            "request_id": id, "model": "m", "ttft_ms": first, "input_tokens": input, "output_tokens": output,
            "cache_read_tokens": read, "cache_creation_tokens": write, "success": "true",
        }),
    )
}

/// The use of a tool in a span.
pub fn tool(id: &str, name: &str, when: (u64, u64)) -> Event {
    span("tool", &format!("s-{id}"), None, when, json!({"tool_name": name, "tool_use_id": id}))
}

pub fn usage(tokens: [u64; 4]) -> Usage {
    let [input, output, cache_read, cache_write] = tokens;
    Usage { input, output, cache_read, cache_write }
}

/// A finished request, as an event.
pub fn finished(at: u64, source: Source, id: &str, tokens: [u64; 4]) -> Event {
    let done = RequestFinished { model: Some("m".into()), usage: usage(tokens), ..Default::default() };
    saw(at, source, Body::RequestFinished(done)).request(id)
}

pub fn started(at: u64, source: Source, id: &str, name: &str) -> Event {
    saw(at, source, Body::ToolStarted { tool: name.into(), mcp_server: None, input: None }).tool(id)
}

pub fn ended(at: u64, source: Source, id: &str, name: &str) -> Event {
    let body =
        Body::ToolFinished { tool: name.into(), ok: Some(true), duration_ms: None, output: None, exit_code: None };
    saw(at, source, body).tool(id)
}

pub fn agent_started(at: u64, id: &str) -> Event {
    saw(at, Source::Hook, Body::AgentStarted { agent_type: Some("Explore".into()), background: None }).agent(id)
}

pub fn agent_ended(at: u64, id: &str) -> Event {
    let body = Body::AgentFinished {
        agent_type: Some("Explore".into()),
        ok: Some(true),
        duration_ms: None,
        tool_uses: None,
        tokens: None,
    };
    saw(at, Source::Hook, body).agent(id)
}

pub fn prompt() -> Event {
    saw(0, Source::Harness, Body::PromptSent)
}

pub fn accepted(at: u64) -> Event {
    saw(at, Source::Harness, Body::RunFinished { outcome: Outcome::Accepted })
}

/// The number, whether it was measured or not.
#[track_caller]
pub fn value(trace: &Trace, name: &str) -> f64 {
    match &trace.metrics[name] {
        Observed::Unknown(why) => panic!("{name} is unknown: {why}"),
        known => *known.value().unwrap(),
    }
}

/// That somebody measured it, and that it is this.
#[track_caller]
pub fn measured(trace: &Trace, name: &str, expected: f64) {
    let found = &trace.metrics[name];
    let close = found.measured().is_some_and(|v| (v - expected).abs() < 1e-6 * expected.abs().max(1.0));
    assert!(close, "{name} is {found:?} and not {expected}");
}

/// That it is about this, and only an estimate.
#[track_caller]
pub fn estimated(trace: &Trace, name: &str, expected: f64) {
    let found = &trace.metrics[name];
    let close =
        matches!(found, Observed::Estimated { value, .. } if (value - expected).abs() < 1e-6 * expected.abs().max(1.0));
    assert!(close, "{name} is {found:?} and not about {expected}");
}

#[track_caller]
pub fn unknown(trace: &Trace, name: &str) {
    assert!(matches!(trace.metrics[name], Observed::Unknown(_)), "{name} is {:?}", trace.metrics[name]);
}

/// How long the path is in each phase, in milliseconds, without the ones that are not there.
pub fn phases(trace: &Trace) -> Vec<(Phase, u64)> {
    trace.path.phases_ns.iter().map(|(phase, time)| (*phase, time / 1_000_000)).collect()
}

/// That the path has no holes and that its phases add up to the whole run.
#[track_caller]
pub fn whole(trace: &Trace) {
    let mut at = trace.timeline.begin_ns;
    for part in &trace.path.segments {
        assert_eq!(part.begin_ns, at, "a hole, or something twice");
        assert!(part.end_ns > part.begin_ns);
        at = part.end_ns;
    }
    assert_eq!(at, trace.timeline.end_ns);
    assert_eq!(trace.path.phases_ns.values().sum::<u64>(), trace.timeline.end_ns - trace.timeline.begin_ns);
}
