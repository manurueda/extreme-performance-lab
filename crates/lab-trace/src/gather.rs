//! From events to things: what each channel says, put together by the names that it gives.
//!
//! Inside of one channel, what has no name is put together by its order: what ends is the oldest of its kind that is
//! still going on. Between channels, see [`crate::join`].

use crate::math::ns;
use crate::thing::{Channel, Failure, Judge, Part, Sight, Things};
use crate::timeline::{Kind, Who};
use lab_core::event::{HostSample, Metric, ProcessSample, Source, Span, Usage};
use lab_core::run::Outcome;
use lab_core::{AgentId, Body, Event, Observed};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

/// The names of the tool that launches a subagent, now and before.
const LAUNCHERS: [&str; 2] = ["Agent", "Task"];

/// Requests with which Claude Code finds out whether it can work. They are not of the task.
const CHECKS: [&str; 3] = ["model_validation", "quota_check", "verify_api_key"];

/// Why nobody knows what a build or a check ended with.
const STOPPED: &str = "it was stopped, or never began";

/// Whether this tool launches subagents.
pub(crate) fn launches(tool: &str) -> bool {
    LAUNCHERS.contains(&tool)
}

/// What the harness says once, and whoever is believed most says best.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Moment(Option<(u8, u64)>);

impl Moment {
    fn hear(&mut self, source: Source, at: u64) {
        let better =
            self.0.is_none_or(|(trust, time)| source.trust() > trust || (source.trust() == trust && at < time));
        if better {
            self.0 = Some((source.trust(), at));
        }
    }

    pub(crate) fn at(self) -> Option<u64> {
        self.0.map(|(_, at)| at)
    }
}

/// What a session says of itself at its end. Only the last one that says something counts, because they grow.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct SessionTotal {
    pub(crate) usage: Option<Usage>,
    pub(crate) cost: Option<f64>,
    pub(crate) thinking: Option<u64>,
}

/// A counter of the telemetry, whether it says what was added or what there is.
#[derive(Debug, Default, Clone, Copy)]
struct Counter {
    before: f64,
    last: f64,
}

impl Counter {
    fn hear(&mut self, metric: &Metric) {
        if !metric.value.is_finite() || metric.value < 0.0 {
            return;
        }
        if metric.delta {
            self.before += metric.value;
        } else {
            // It went back, so its program started again and counts from zero.
            if metric.value < self.last {
                self.before += self.last;
            }
            self.last = metric.value;
        }
    }
}

/// How often hooks ran, as the telemetry says it: the stream only shows some of them. All those of one moment are one.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Hooks {
    pub(crate) run: u64,
    /// Those of which it says how they ended.
    pub(crate) ended: u64,
    /// Those that failed without stopping anything.
    pub(crate) failed: u64,
    /// Those that stopped what was going to happen.
    pub(crate) blocked: u64,
}

/// All that the events say, before anybody joins anything between channels.
#[derive(Debug, Default)]
pub(crate) struct Gathered {
    pub(crate) things: Things,
    pub(crate) prompt: Moment,
    pub(crate) delivery: Moment,
    pub(crate) session: Moment,
    pub(crate) finish: Option<(u64, Outcome)>,
    /// The first and the last time that anybody saw something, apart from the machine.
    pub(crate) seen: Option<(u64, u64)>,
    /// The first and the last time that each agent was seen doing something.
    pub(crate) agent_seen: BTreeMap<String, (u64, u64)>,
    pub(crate) sessions: BTreeMap<Channel, BTreeMap<String, SessionTotal>>,
    /// Who asked the model or used a tool in each session. Nothing is the main agent, or nobody says who.
    pub(crate) workers: BTreeMap<String, BTreeSet<Option<String>>>,
    pub(crate) session_ends: Vec<u64>,
    /// When Claude Code was stopped in the middle of whatever it did.
    pub(crate) cuts: Vec<u64>,
    /// When a session last said what it had spent.
    pub(crate) last_word: Option<u64>,
    /// The most of any limit of the account that the provider said was used, from 0 to 1.
    pub(crate) limit_used: Option<f64>,
    pub(crate) hooks: Hooks,
    counters: BTreeMap<(&'static str, String), Counter>,
    pub(crate) host: Vec<(u64, HostSample)>,
    pub(crate) processes: BTreeMap<(String, u32), Vec<(u64, ProcessSample)>>,
    /// Whether somebody said that there were servers of MCP, or that there were none.
    has_servers: Option<bool>,
    /// Whether the telemetry told of what happened, and not only numbers and spans. It tells of each server.
    has_logs: bool,
    pub(crate) sources: BTreeSet<Source>,
    pub(crate) runs: BTreeSet<String>,
    pub(crate) unread: usize,
    /// Whether anybody says that there were subagents.
    pub(crate) has_agents: bool,
    /// Whether the simulated provider was told whose each request is.
    sim_names_agents: bool,
}

/// What a request without a name needs, to know which event is of which.
struct Current {
    place: usize,
    named: bool,
    closed: bool,
    attempt: Option<u32>,
    failing: bool,
}

/// What we need to know of the spans before reading them.
struct SpanPlace<'a> {
    name: &'a str,
    parent: Option<&'a str>,
    tool: Option<String>,
    agent: Option<String>,
}

fn text(span: &Span, key: &str) -> Option<String> {
    match span.attributes.get(key)? {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn number(span: &Span, key: &str) -> Option<f64> {
    match span.attributes.get(key)? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
    .filter(|n| n.is_finite() && *n >= 0.0)
}

fn count(span: &Span, key: &str) -> Option<u64> {
    number(span, key).map(|n| n as u64)
}

fn flag(span: &Span, key: &str) -> Option<bool> {
    match span.attributes.get(key)? {
        Value::Bool(yes) => Some(*yes),
        Value::String(text) => text.parse().ok(),
        _ => None,
    }
}

fn agent_of(event: &Event) -> Option<String> {
    let said = event.agent_id.as_ref().map(|id| id.as_str().to_owned());
    match &event.body {
        Body::Span(span) => said.or_else(|| text(span, "agent_id")),
        _ => said,
    }
}

fn tool_of(event: &Event) -> Option<String> {
    let said = event.tool_call_id.as_ref().map(|id| id.as_str().to_owned());
    match &event.body {
        Body::Span(span) => said.or_else(|| text(span, "tool_use_id")).or_else(|| text(span, "gen_ai.tool.call.id")),
        _ => said,
    }
}

/// Whether the source says that this command compiles or tests. Without that, it is a tool like any other.
fn builds(class: Option<&str>, program: Option<&str>) -> bool {
    const WORDS: [&str; 14] = [
        "build",
        "builds",
        "compile",
        "compiler",
        "compilation",
        "test",
        "tests",
        "testing",
        "cargo",
        "rustc",
        "nextest",
        "make",
        "pytest",
        "vitest",
    ];
    const PROGRAMS: [&str; 22] = [
        "cargo",
        "rustc",
        "cargo-nextest",
        "nextest",
        "make",
        "gmake",
        "cmake",
        "ninja",
        "cc",
        "c++",
        "gcc",
        "g++",
        "clang",
        "clang++",
        "tsc",
        "pytest",
        "jest",
        "vitest",
        "xcodebuild",
        "bazel",
        "gradle",
        "mvn",
    ];
    let of_class = class.is_some_and(|class| {
        class.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|word| WORDS.contains(&word))
    });
    of_class || program.is_some_and(|p| PROGRAMS.contains(&p.rsplit('/').next().unwrap_or(p)))
}

/// No run has more than this of anything, so whatever a broken line says, the sums fit.
const MOST: u64 = 1 << 40;

/// What was used, if it was something.
fn used(usage: Usage) -> Option<Usage> {
    let usage = Usage {
        input: usage.input.min(MOST),
        output: usage.output.min(MOST),
        cache_read: usage.cache_read.min(MOST),
        cache_write: usage.cache_write.min(MOST),
    };
    (usage != Usage::default()).then_some(usage)
}

/// The server in the name of a tool, as Claude Code writes it: `mcp__server__tool`.
fn server_in(tool: &str) -> Option<String> {
    if tool == "mcp_tool" {
        return Some("unnamed".to_owned());
    }
    let (server, _) = tool.strip_prefix("mcp__")?.split_once("__")?;
    Some(server.to_owned())
}

impl Gathered {
    /// Whether there were servers of MCP that are processes of this machine. Nothing if nobody would have said it.
    pub(crate) fn servers(&self) -> Option<bool> {
        self.has_servers.or(self.has_logs.then_some(false))
    }

    /// Reads the events of one run, which have to be in order.
    pub(crate) fn read(events: &[&Event]) -> Self {
        let mut spans: HashMap<&str, SpanPlace> = HashMap::new();
        let mut all = Self::default();
        for event in events {
            all.sources.insert(event.source);
            // A span is told as these too, and spans say nothing of servers.
            let is_no_log = matches!(
                event.body,
                Body::Metric(_)
                    | Body::Span(_)
                    | Body::RequestStarted { .. }
                    | Body::RequestFirstEvent
                    | Body::ToolStarted { .. }
                    | Body::PermissionAsked { .. }
            );
            all.has_logs |= event.source == Source::Otel && !is_no_log;
            all.runs.extend(event.run_id.as_ref().map(|id| id.as_str().to_owned()));
            all.sim_names_agents |= event.source == Source::Sim && event.agent_id.is_some();
            all.has_agents |= agent_of(event).is_some()
                || match &event.body {
                    Body::AgentStarted { .. } | Body::AgentFinished { .. } => true,
                    Body::ToolStarted { tool, .. } | Body::ToolFinished { tool, .. } => launches(tool),
                    Body::Span(span) => text(span, "tool_name").is_some_and(|tool| launches(&tool)),
                    _ => false,
                };
            let works = matches!(
                &event.body,
                Body::RequestStarted { .. }
                    | Body::RequestFinished(_)
                    | Body::ToolStarted { .. }
                    | Body::ToolFinished { .. }
                    | Body::AgentStarted { .. }
                    | Body::AgentFinished { .. }
            ) || matches!(
                // The other spans do not say whose they are.
                &event.body,
                Body::Span(span) if ["claude_code.llm_request", "claude_code.tool"].contains(&span.name.as_str())
            );
            if let (true, Some(session)) = (works, &event.session_id) {
                all.workers.entry(session.as_str().to_owned()).or_default().insert(agent_of(event));
            }
            if let Body::Span(span) = &event.body {
                spans.insert(
                    &span.span_id,
                    SpanPlace {
                        name: &span.name,
                        parent: span.parent_span_id.as_deref(),
                        tool: tool_of(event),
                        agent: agent_of(event),
                    },
                );
            }
        }
        let mut reader = Reader { all, spans, open: HashMap::new(), current: HashMap::new() };
        for event in events {
            reader.event(event);
        }
        reader.all
    }

    /// The tokens and the cost that the counters of the telemetry add up to.
    pub(crate) fn counted(&self) -> (Option<Usage>, Option<f64>) {
        let sum = |name: &str| {
            let mut found =
                self.counters.iter().filter(|((n, _), _)| *n == name).map(|(_, c)| c.before + c.last).peekable();
            found.peek().is_some().then(|| found.sum::<f64>())
        };
        let parts = [sum("input"), sum("output"), sum("cacheRead"), sum("cacheCreation")];
        let usage = parts.iter().any(Option::is_some).then(|| {
            let [input, output, cache_read, cache_write] = parts.map(|n| n.unwrap_or(0.0).round() as u64);
            Usage { input, output, cache_read, cache_write }
        });
        (usage, sum("cost"))
    }
}

struct Reader<'a> {
    all: Gathered,
    spans: HashMap<&'a str, SpanPlace<'a>>,
    /// What has begun and has no name, the oldest first.
    open: HashMap<(Kind, Channel, Option<Who>, String), VecDeque<usize>>,
    current: HashMap<(Channel, Option<Who>), Current>,
}

impl Reader<'_> {
    /// Who did it. Nothing if the source does not say, and then it can be the main one or not.
    fn who(&self, event: &Event) -> Option<Who> {
        if let Some(id) = agent_of(event) {
            return Some(Who::Agent(AgentId::new(id)));
        }
        if !self.all.has_agents {
            return Some(Who::Main);
        }
        match (event.source, &event.body) {
            // The stream does not say whose request is tried again, or whose hooks run.
            (Source::Cli, Body::RequestFailed(_) | Body::HookStarted { .. } | Body::HookFinished { .. }) => None,
            (Source::Cli | Source::Hook | Source::Transcript | Source::Harness, _) => Some(Who::Main),
            (Source::Sim, _) => self.all.sim_names_agents.then_some(Who::Main),
            (Source::Otel, Body::Span(span)) => {
                matches!(span.name.as_str(), "claude_code.llm_request" | "claude_code.tool").then_some(Who::Main)
            }
            (Source::Otel, Body::RequestFinished(request)) => {
                let asked = request.query_source.as_deref()?;
                (asked.starts_with("repl_main_thread") || asked == "sdk" || asked == "main").then_some(Who::Main)
            }
            _ => None,
        }
    }

    /// Something begins. With a name or without.
    fn begin(&mut self, kind: Kind, channel: Channel, ids: &[String], sight: Sight) -> usize {
        let place = if ids.is_empty() { self.all.things.fresh(kind) } else { self.all.things.named(kind, ids) };
        let key = (kind, channel, sight.who.clone(), sight.name.clone().unwrap_or_default());
        self.open.entry(key).or_default().push_back(place);
        self.all.things.see(place, channel, sight);
        place
    }

    /// Something ends. If it has no name, it is the oldest of those that go on.
    fn end(&mut self, kind: Kind, channel: Channel, ids: &[String], sight: Sight) -> usize {
        let place = if ids.is_empty() {
            let key = (kind, channel, sight.who.clone(), sight.name.clone().unwrap_or_default());
            let mut going = None;
            while let Some(place) = self.open.get_mut(&key).and_then(VecDeque::pop_front) {
                let ended =
                    self.all.things.get(place).and_then(|t| t.sights.get(&channel)).is_some_and(|s| s.end.is_some());
                if !ended {
                    going = Some(place);
                    break;
                }
            }
            going.unwrap_or_else(|| self.all.things.fresh(kind))
        } else {
            self.all.things.named(kind, ids)
        };
        self.all.things.see(place, channel, sight);
        place
    }

    /// Something of a request. `begins` if it is its first try, `closes` if nothing of it can come later.
    fn request(&mut self, channel: Channel, ids: &[String], sight: Sight, begins: bool, closes: bool) {
        let key = (channel, sight.who.clone());
        let failure = sight.failures.last().copied();
        let current = self.current.get(&key).filter(|c| !c.closed);
        let place = if ids.is_empty() {
            let same = current.filter(|c| {
                let again = failure.is_some_and(|f| f.attempt.is_some() && f.attempt <= c.attempt);
                !again && (!begins || c.failing)
            });
            same.map(|c| c.place).unwrap_or_else(|| self.all.things.fresh(Kind::Request))
        } else {
            let nameless = current.filter(|c| !c.named).map(|c| c.place);
            let seen = |all: &Gathered| {
                let place = all.things.find(Kind::Request, &ids[0]);
                place.and_then(|p| all.things.get(p)).is_some_and(|t| t.sights.contains_key(&channel))
            };
            let known = seen(&self.all);
            let place = self.all.things.named(Kind::Request, ids);
            match nameless {
                Some(other) if !known => self.all.things.merge(place, other),
                _ => place,
            }
        };
        self.all.things.see(place, channel, sight);
        let attempt = failure
            .and_then(|f| f.attempt)
            .or_else(|| self.current.get(&key).filter(|c| c.place == place).and_then(|c| c.attempt));
        let failing = failure.is_some();
        self.current.insert(key, Current { place, named: !ids.is_empty(), closed: closes, attempt, failing });
    }

    fn event(&mut self, event: &Event) {
        let at = event.at.mono_ns;
        let who = self.who(event);
        let channel = Channel::new(event.source, Part::Events);
        let sight = Sight { who, ..Sight::default() };
        let tool_id: Vec<String> = tool_of(event).into_iter().collect();
        let request_id: Vec<String> = event.request_id.iter().map(|id| id.as_str().to_owned()).collect();
        self.seen(event);
        match &event.body {
            Body::RunStarted(_)
            | Body::SentBack { .. }
            | Body::PieceStarted { .. }
            | Body::PieceFinished { .. }
            | Body::Note { .. } => {}
            Body::Cut { .. } => self.all.cuts.push(at),
            Body::RateLimit { used, .. } => {
                let used = used.filter(|used| used.is_finite() && *used >= 0.0);
                self.all.limit_used = self.all.limit_used.into_iter().chain(used).max_by(f64::total_cmp);
            }
            Body::PromptSent => self.all.prompt.hear(event.source, at),
            Body::FirstDelivery => self.all.delivery.hear(event.source, at),
            Body::RunFinished { outcome } => self.all.finish = Some((at, outcome.clone())),
            Body::SessionStarted(session) => {
                self.all.session.hear(event.source, at);
                let has = session.mcp_servers.map(|count| count > 0);
                self.all.has_servers = self.all.has_servers.max(has);
            }
            Body::SessionFinished(session) => {
                self.all.session_ends.push(at);
                if session.usage.and_then(used).is_some() || session.cost_usd.is_some_and(|cost| cost > 0.0) {
                    self.all.last_word = self.all.last_word.max(Some(at));
                }
                let id = event.session_id.as_ref().map(|id| id.as_str().to_owned()).unwrap_or_default();
                let total = self.all.sessions.entry(channel).or_default().entry(id).or_default();
                total.usage = session.usage.and_then(used).or(total.usage);
                total.thinking = session.thinking_tokens.or(total.thinking);
                total.cost = session.cost_usd.filter(|c| *c > 0.0).or(total.cost);
            }
            Body::CheckStarted { check } => {
                self.begin(Kind::Check, channel, &[], Sight { name: Some(check.clone()), begin: Some(at), ..sight });
            }
            Body::CheckFinished { check, passed, exit_code } => {
                let sight = Sight {
                    name: Some(check.clone()),
                    end: Some(at),
                    ok: Some(*passed),
                    exit_code: Some(Observed::from_option(*exit_code, STOPPED)),
                    ..sight
                };
                self.end(Kind::Check, channel, &[], sight);
            }
            Body::AgentStarted { agent_type, background } => {
                let ids: Vec<String> = agent_of(event).into_iter().chain(tool_id).collect();
                let sight = Sight {
                    name: agent_type.clone(),
                    begin: Some(at),
                    background: *background,
                    parent: event.parent_id.as_ref().map(|id| id.as_str().to_owned()),
                    ..Sight::default()
                };
                self.begin(Kind::Agent, channel, &ids, sight);
            }
            Body::AgentFinished { agent_type, ok, duration_ms, .. } => {
                let ids: Vec<String> = agent_of(event).into_iter().chain(tool_id).collect();
                let sight = Sight {
                    name: agent_type.clone(),
                    end: Some(at),
                    lasted: duration_ms.and_then(ns),
                    ok: *ok,
                    parent: event.parent_id.as_ref().map(|id| id.as_str().to_owned()),
                    ..Sight::default()
                };
                self.end(Kind::Agent, channel, &ids, sight);
            }
            Body::RequestStarted { model } => {
                let sight = Sight { begin: Some(at), model: model.clone(), ..sight };
                self.request(channel, &request_id, sight, true, false);
            }
            Body::RequestFirstEvent => {
                self.request(channel, &request_id, Sight { first: Some(at), ..sight }, false, false);
            }
            Body::StreamChunk { bytes, .. } => {
                self.request(
                    channel,
                    &request_id,
                    Sight { chunks: vec![(at, (*bytes).min(MOST))], ..sight },
                    false,
                    false,
                );
            }
            Body::RequestFinished(request) => {
                if request.query_source.as_deref().is_some_and(|q| CHECKS.contains(&q)) {
                    return;
                }
                let sight = Sight {
                    end: Some(at),
                    lasted: request.duration_ms.and_then(ns),
                    first_after: request.ttft_ms.and_then(ns),
                    model: request.model.clone(),
                    usage: used(request.usage),
                    cost: request.cost_usd.filter(|c| c.is_finite() && *c >= 0.0),
                    attempts: request.attempts,
                    ok: Some(true),
                    ..sight
                };
                self.request(channel, &request_id, sight, false, true);
            }
            Body::RequestFailed(failed) => {
                let failure = Failure {
                    at,
                    status: failed.status,
                    attempt: failed.attempt,
                    wait: failed.retry_in_ms.and_then(ns),
                    last: failed.last,
                };
                let sight = Sight { failures: vec![failure], model: failed.model.clone(), ..sight };
                self.request(channel, &request_id, sight, false, failed.last);
            }
            Body::ToolStarted { tool, mcp_server, input } => {
                let sight = Sight {
                    name: Some(tool.clone()),
                    begin: Some(at),
                    server: mcp_server.clone().or_else(|| server_in(tool)),
                    input: input.as_ref().and_then(|i| i.fingerprint.clone()),
                    ..sight
                };
                self.begin(Kind::Tool, channel, &tool_id, sight);
            }
            Body::ToolFinished { tool, ok, duration_ms, exit_code, .. } => {
                let sight = Sight {
                    name: Some(tool.clone()),
                    end: Some(at),
                    lasted: duration_ms.and_then(ns),
                    ok: *ok,
                    exit_code: exit_code.clone(),
                    server: server_in(tool),
                    ..sight
                };
                self.end(Kind::Tool, channel, &tool_id, sight);
            }
            Body::PermissionAsked { tool } => {
                let sight = Sight { name: Some(tool.clone()), begin: Some(at), ..sight };
                self.begin(Kind::Permission, channel, &tool_id, sight);
            }
            Body::PermissionAnswered { tool, allowed, by, waited_ms } => {
                let judge = match by {
                    Some(by) => Some(Judge::of(by)),
                    // The stream says why something was denied, unless somebody had to be asked and nobody was there.
                    None => (event.source == Source::Cli && !allowed).then_some(Judge::Nobody),
                };
                let sight = Sight {
                    name: Some(tool.clone()),
                    end: Some(at),
                    lasted: waited_ms.and_then(ns),
                    ok: Some(*allowed),
                    judge,
                    ..sight
                };
                self.end(Kind::Permission, channel, &tool_id, sight);
            }
            Body::HookStarted { hook_event, name } => {
                self.all.hooks.run += u64::from(event.source == Source::Otel);
                let ids = hook_ids(hook_event, &tool_id, name.as_deref());
                self.begin(
                    Kind::Hook,
                    channel,
                    &ids,
                    Sight { name: Some(hook_event.clone()), begin: Some(at), ..sight },
                );
            }
            Body::HookFinished { hook_event, name, duration_ms, ok, blocked } => {
                if event.source == Source::Otel {
                    self.all.hooks.ended += u64::from(ok.is_some());
                    self.all.hooks.blocked += u64::from(*blocked == Some(true));
                    self.all.hooks.failed += u64::from(*ok == Some(false) && *blocked != Some(true));
                }
                let ids = hook_ids(hook_event, &tool_id, name.as_deref());
                let sight = Sight {
                    name: Some(hook_event.clone()),
                    end: Some(at),
                    lasted: duration_ms.and_then(ns),
                    ok: *ok,
                    ..sight
                };
                self.end(Kind::Hook, channel, &ids, sight);
            }
            Body::CompactionStarted { .. } => {
                self.begin(Kind::Compaction, channel, &[], Sight { begin: Some(at), ..sight });
            }
            Body::CompactionFinished { duration_ms, ok, .. } => {
                let sight = Sight { end: Some(at), lasted: duration_ms.and_then(ns), ok: *ok, ..sight };
                self.end(Kind::Compaction, channel, &[], sight);
            }
            Body::McpConnection { server, status, duration_ms, transport } => {
                // One that is somewhere else is no process of here.
                if transport.as_deref().is_none_or(|transport| transport == "stdio") {
                    self.all.has_servers = Some(true);
                }
                // One that goes away later is not a wait.
                if let Some(lasted) = duration_ms.and_then(ns) {
                    let ok = Some(status == "connected");
                    let sight = Sight { name: server.clone(), end: Some(at), lasted: Some(lasted), ok, ..sight };
                    let place = self.all.things.fresh(Kind::McpConnection);
                    self.all.things.see(place, channel, sight);
                }
            }
            Body::HostSample(sample) => self.all.host.push((at, sample.clone())),
            Body::ProcessSample(sample) => {
                let key = (sample.label.clone(), sample.pid);
                self.all.processes.entry(key).or_default().push((at, sample.clone()));
            }
            Body::BuildQueued { ticket, label } => {
                let sight = Sight { name: Some(label.clone()), queued: Some(at), ..sight };
                self.build(channel, *ticket, sight);
            }
            Body::BuildStarted { ticket, label, .. } => {
                self.build(channel, *ticket, Sight { name: Some(label.clone()), begin: Some(at), ..sight });
            }
            Body::BuildFinished { ticket, label, exit_code } => {
                let ok = Some(*exit_code == Some(0));
                let exit_code = Some(Observed::from_option(*exit_code, STOPPED));
                self.build(
                    channel,
                    *ticket,
                    Sight { name: Some(label.clone()), end: Some(at), ok, exit_code, ..sight },
                );
            }
            Body::Span(span) => self.span(event, span, sight),
            Body::Metric(metric) => self.metric(event, metric),
            Body::Unknown => self.all.unread += 1,
        }
    }

    /// Who and when, whatever it was.
    fn seen(&mut self, event: &Event) {
        let at = event.at.mono_ns;
        let until = match &event.body {
            Body::HostSample(_)
            | Body::ProcessSample(_)
            | Body::Metric(_)
            | Body::Note { .. }
            | Body::RunStarted(_) => return,
            Body::Span(span) => at.saturating_add(span.duration_ns),
            _ => at,
        };
        let (from, to) = self.all.seen.unwrap_or((at, until));
        self.all.seen = Some((from.min(at), to.max(until)));
        let Some(agent) = agent_of(event) else { return };
        let place = self.all.things.named(Kind::Agent, std::slice::from_ref(&agent));
        let parent = event.parent_id.as_ref().map(|id| id.as_str().to_owned()).or_else(|| match &event.body {
            Body::Span(span) => text(span, "parent_agent_id"),
            _ => None,
        });
        let channel = Channel::new(event.source, Part::Events);
        self.all.things.see(place, channel, Sight { parent, ..Sight::default() });
        if !matches!(event.body, Body::AgentStarted { .. } | Body::AgentFinished { .. }) {
            let (from, to) = self.all.agent_seen.get(&agent).copied().unwrap_or((at, until));
            self.all.agent_seen.insert(agent, (from.min(at), to.max(until)));
        }
    }

    fn build(&mut self, channel: Channel, ticket: u64, sight: Sight) {
        let place = self.all.things.named(Kind::Build, &[format!("ticket:{ticket}")]);
        self.all.things.see(place, channel, sight);
    }

    fn metric(&mut self, event: &Event, metric: &Metric) {
        let kind = metric.attributes.get("type").and_then(Value::as_str);
        let what = match (metric.name.as_str(), kind) {
            ("claude_code.token.usage", Some("input")) => "input",
            ("claude_code.token.usage", Some("output")) => "output",
            ("claude_code.token.usage", Some("cacheRead")) => "cacheRead",
            ("claude_code.token.usage", Some("cacheCreation")) => "cacheCreation",
            ("claude_code.cost.usage", _) => "cost",
            _ => return,
        };
        let session = event.session_id.as_ref().map(|id| id.as_str()).unwrap_or_default();
        let series = format!("{session} {}", serde_json::to_string(&metric.attributes).unwrap_or_default());
        self.all.counters.entry((what, series)).or_default().hear(metric);
    }

    fn span(&mut self, event: &Event, span: &Span, sight: Sight) {
        let begin = event.at.mono_ns;
        let channel = Channel::new(event.source, Part::Spans);
        let own = format!("span:{}", span.span_id);
        let sight = Sight { begin: Some(begin), end: Some(begin.saturating_add(span.duration_ns)), ..sight };
        let ok = flag(span, "success").or(span.failed.then_some(false));
        let tool = tool_of(event);
        let place = self.spans.get(span.span_id.as_str());
        let above = place.and_then(|p| p.parent).and_then(|p| self.spans.get(p));
        let tool_above = above.and_then(|p| p.tool.clone());
        // What is inside of a tool is of whom that tool is, and only the tool says it.
        let agent_above = above.and_then(|p| p.agent.clone()).map(|id| Who::Agent(AgentId::new(id)));
        self.launched_by(event, span);
        match span.name.as_str() {
            "claude_code.llm_request" => {
                if text(span, "query_source").is_some_and(|q| CHECKS.contains(&q.as_str())) {
                    return;
                }
                let mut ids: Vec<String> = event.request_id.iter().map(|id| id.as_str().to_owned()).collect();
                ids.extend(
                    ["request_id", "gen_ai.response.id", "client_request_id"].iter().filter_map(|k| text(span, k)),
                );
                ids.push(own);
                let usage = Usage {
                    input: count(span, "input_tokens").unwrap_or(0),
                    output: count(span, "output_tokens").unwrap_or(0),
                    cache_read: count(span, "cache_read_tokens").unwrap_or(0),
                    cache_write: count(span, "cache_creation_tokens").unwrap_or(0),
                };
                let ok = ok.unwrap_or(true);
                let end = sight.end.unwrap_or(begin);
                let attempt = count(span, "attempt").map(|n| n.min(1000) as u32);
                let failure = (!ok).then(|| Failure {
                    at: end,
                    status: count(span, "status_code").and_then(|n| u16::try_from(n).ok()),
                    attempt,
                    wait: None,
                    last: true,
                });
                let sight = Sight {
                    first_after: number(span, "ttft_ms").and_then(ns),
                    model: text(span, "model").or_else(|| text(span, "gen_ai.request.model")),
                    usage: used(usage),
                    attempts: attempt,
                    failures: failure.into_iter().collect(),
                    ok: Some(ok),
                    ..sight
                };
                let place = self.all.things.named(Kind::Request, &ids);
                self.all.things.see(place, channel, sight);
            }
            "claude_code.tool" => {
                let name = text(span, "tool_name").or_else(|| text(span, "tool_name_safe"));
                let ids: Vec<String> = tool.into_iter().chain([own]).collect();
                let sight = Sight {
                    server: name.as_deref().and_then(server_in),
                    build: builds(text(span, "bash_command_class").as_deref(), text(span, "bash_argv0").as_deref()),
                    name,
                    ok,
                    ..sight
                };
                let place = self.all.things.named(Kind::Tool, &ids);
                self.all.things.see(place, channel, sight);
            }
            "claude_code.tool.execution" => {
                let above = span.parent_span_id.as_ref().map(|id| format!("span:{id}"));
                let ids: Vec<String> = tool.or(tool_above).into_iter().chain(above).collect();
                if !ids.is_empty() {
                    let place = self.all.things.named(Kind::Tool, &ids);
                    let who = agent_above.or(sight.who);
                    let inside = Channel::new(event.source, Part::Inside);
                    self.all.things.see(place, inside, Sight { who, ok, ..sight });
                }
            }
            "claude_code.tool.blocked_on_user" => {
                let id = tool.or(tool_above).unwrap_or(own);
                // A wait that was cancelled has no answer.
                let ok = match text(span, "decision").as_deref() {
                    Some("accept") => Some(true),
                    Some("reject") => Some(false),
                    _ => None,
                };
                let judge = ok.and(text(span, "source")).map(|by| Judge::of(&by));
                let place = self.all.things.named(Kind::Permission, &[id]);
                let who = agent_above.or(sight.who);
                self.all.things.see(place, channel, Sight { who, ok, judge, ..sight });
            }
            "claude_code.hook" => {
                let hook = text(span, "hook_event");
                let ids = hook_ids(hook.as_deref().unwrap_or_default(), &Vec::from_iter(tool), None);
                let ids = if ids.is_empty() { vec![own] } else { ids };
                let place = self.all.things.named(Kind::Hook, &ids);
                self.all.things.see(place, channel, Sight { name: hook, ok, ..sight });
            }
            _ => {}
        }
    }

    /// The spans of a subagent are inside of the tool that launched it, and that says which one it was.
    fn launched_by(&mut self, event: &Event, span: &Span) {
        let Some(agent) = agent_of(event) else { return };
        let mut above = span.parent_span_id.as_deref();
        let mut visited = HashSet::new();
        while let Some(id) = above.filter(|id| visited.len() < 64 && visited.insert(id.to_string())) {
            let Some(place) = self.spans.get(id) else { return };
            // The body of a tool does not say whose it is, so the tool itself has to.
            if place.name == "claude_code.tool" && place.agent.as_ref() != Some(&agent) {
                if let Some(tool) = place.tool.clone() {
                    self.all.things.named(Kind::Agent, &[agent, tool]);
                }
                return;
            }
            above = place.parent;
        }
    }
}

/// The hooks of one event for one use of a tool are one thing, unless the source says which one it is.
fn hook_ids(hook: &str, tool: &[String], name: Option<&str>) -> Vec<String> {
    tool.iter().map(|id| format!("{hook}/{id}/{}", name.filter(|n| !n.starts_with(hook)).unwrap_or_default())).collect()
}
