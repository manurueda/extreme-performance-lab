//! What `claude -p --output-format stream-json` prints, as events.
//!
//! Each line is one JSON object. It is documented in part, it changes, and it tells the same thing several times, so
//! this takes what it knows and counts the rest. What was learnt from the real program (2.1.358) and is not obvious:
//!
//! - Lines of `system`, `assistant` and `user` say when they were written. Pieces of an answer do not, so for those it
//!   counts when they reach us.
//! - The pieces are only of the main agent, and only there with `--include-partial-messages`. The name of a request
//!   comes with its first whole block, so what came before waits for it.
//! - The tokens written are a placeholder everywhere but in the last piece of an answer and in the results. So nobody
//!   says here what a request of a subagent used, and we do not either.
//! - An answer that was cut gets an ending that the provider never sent, marked with `abandoned_blocks`.
//! - There is one result for each turn, and one more each time that an agent of the background ends.
//! - A turn that the provider ended with an error says `success` in its subtype, and `is_error`. What went wrong is in
//!   the line before.
//! - An answer without room for its end, or that the model refused, comes as an error of the turn. No request failed.

use crate::moment::{Anchor, before, between, duration};
use crate::words::{Names, exit_code, mcp_server, name, seal, seal_answer};
use jiff::Timestamp;
use lab_core::event::{
    Body, ChunkOf, Event, RequestFailed, RequestFinished, SessionFinished, SessionStarted, Source, Usage,
};
use lab_core::private::Sealer;
use lab_core::{SessionId, Stamp};
use serde_json::Value;
use std::collections::BTreeMap;

/// How many things without an end we remember at once.
const MOST: usize = 100_000;

/// How many limits of an account we take from one line. It has two or three.
const MOST_LIMITS: usize = 16;

/// What the times mean.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Time {
    /// The lines come while the program prints them, so when they reach us says something.
    Live,
    /// Somebody kept them. A line that does not say its time has the one of the line before.
    Saved,
}

/// Claude Code said that it had finished a turn.
#[derive(Debug, Clone, PartialEq)]
pub struct Turn {
    /// When we heard it.
    pub at: Stamp,
    /// Whether it says that it went well.
    pub ok: bool,
    /// How it ended, as Claude Code calls it.
    pub reason: Option<String>,
    /// Whether it is only the answer to an agent of the background that has ended.
    pub notification: bool,
}

/// What was in the stream, apart from the events.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seen {
    /// Lines of JSON that we read.
    pub lines: u64,
    /// Lines that are not JSON.
    pub broken: u64,
    /// Kinds of lines that this version does not know, and how many of each.
    pub unknown: BTreeMap<String, u64>,
    /// The session.
    pub session: Option<SessionId>,
    /// The turns that ended.
    pub turns: Vec<Turn>,
    /// Whether there were pieces of answers. Without them, nobody says when a request begins.
    pub pieces: bool,
    /// Whether fast mode was ever on. Then this run cannot be compared.
    pub fast: bool,
    /// The model, as the session says it.
    pub model: Option<String>,
    /// The version of Claude Code.
    pub version: Option<String>,
}

/// An answer of the main agent that is coming.
#[derive(Debug)]
struct Coming {
    started: Stamp,
    ttft_ms: Option<f64>,
    model: Option<String>,
    request: Option<String>,
    usage: Usage,
    speed: Option<String>,
    stop_reason: Option<String>,
    /// What waits for the name of the request.
    held: Vec<Event>,
}

/// Reads a stream, one line after another.
#[derive(Debug)]
pub struct Parser {
    time: Time,
    sealer: Option<Sealer>,
    seen: Seen,
    /// The first time that a saved stream says.
    anchor: Option<Anchor>,
    last: Option<Stamp>,
    /// When the main agent said that it asks.
    asking: Option<Stamp>,
    coming: Option<Coming>,
    /// Which tool each use is of, and by which agent.
    tools: BTreeMap<String, (String, Option<String>)>,
    /// Which agent each use of a tool launched.
    launched: BTreeMap<String, String>,
    /// The agents that go on, with their type.
    agents: BTreeMap<String, Option<String>>,
    ended: BTreeMap<String, Stamp>,
    hooks: BTreeMap<String, Stamp>,
    /// What Claude Code calls that which ended the turn.
    error: Option<String>,
}

/// Keeps it, if there is room.
fn remember<T>(all: &mut BTreeMap<String, T>, name: String, what: T) {
    if all.len() < MOST {
        all.insert(name, what);
    }
}

fn text(value: &Value) -> Option<String> {
    value.as_str().filter(|text| !text.is_empty()).map(str::to_owned)
}

/// A field that has one name in what is documented and another in what is sent.
fn either<'a>(value: &'a Value, one: &str, other: &str) -> &'a Value {
    value.get(one).unwrap_or(&value[other])
}

/// The names of the tools. Somebody chooses those of an MCP server, so neither many nor long ones are kept.
fn tool_names(tools: &Value) -> Vec<String> {
    const MOST: usize = 512;
    const LONGEST: usize = 128;
    let names = tools.as_array().into_iter().flatten().filter_map(name);
    names.filter(|name| !name.is_empty() && name.chars().count() <= LONGEST).take(MOST).collect()
}

/// The names of the plugins that somebody gave it, without those that it brings. Nothing if it does not say all of them.
fn plugin_names(plugins: &Value) -> Option<Vec<String>> {
    const MOST: usize = 512;
    let all = plugins.as_array().filter(|all| all.len() <= MOST)?;
    let brought = |one: &&Value| {
        one["path"] == "builtin" || one["source"].as_str().is_some_and(|source| source.ends_with("@builtin"))
    };
    all.iter().filter(|one| !brought(one)).map(|one| name(&one["name"])).collect()
}

fn count(value: &Value) -> Option<u64> {
    value.as_array().map(|all| all.len() as u64)
}

/// What the provider answered to the request that ended this turn.
fn status_of(line: &Value) -> Option<u16> {
    line["api_error_status"].as_u64().and_then(|status| u16::try_from(status).ok())
}

/// The tokens, as the API writes them.
fn usage(value: &Value) -> Usage {
    let get = |name: &str| value[name].as_u64().unwrap_or(0);
    Usage {
        input: get("input_tokens"),
        output: get("output_tokens"),
        cache_read: get("cache_read_input_tokens"),
        cache_write: get("cache_creation_input_tokens"),
    }
}

/// All the tokens of a session: of every model, and of the subagents too.
fn total(models: &Value) -> Option<Usage> {
    let models = models.as_object().filter(|models| !models.is_empty())?;
    let one = |model: &Value| {
        let get = |name: &str| model[name].as_u64().unwrap_or(0);
        Usage {
            input: get("inputTokens"),
            output: get("outputTokens"),
            cache_read: get("cacheReadInputTokens"),
            cache_write: get("cacheCreationInputTokens"),
        }
    };
    Some(models.values().map(one).sum())
}

/// Of what a session wrote, how much was reasoning. Nothing if some model does not say it.
fn thinking(models: &Value) -> Option<u64> {
    let models = models.as_object().filter(|models| !models.is_empty())?;
    models.values().map(|model| model["thinkingTokens"].as_u64()).sum()
}

impl Parser {
    /// Nothing read yet. With a key, what is private gets a fingerprint, and if not only its size.
    pub fn new(time: Time, sealer: Option<Sealer>) -> Self {
        Self {
            time,
            sealer,
            seen: Seen::default(),
            anchor: None,
            last: None,
            asking: None,
            coming: None,
            tools: BTreeMap::new(),
            launched: BTreeMap::new(),
            agents: BTreeMap::new(),
            ended: BTreeMap::new(),
            hooks: BTreeMap::new(),
            error: None,
        }
    }

    /// What was in it until now.
    pub fn seen(&self) -> &Seen {
        &self.seen
    }

    /// Reads one line, that reached us at `heard`.
    pub fn line(&mut self, line: &[u8], heard: Stamp) -> Vec<Event> {
        if line.iter().all(u8::is_ascii_whitespace) {
            return Vec::new();
        }
        let Ok(line) = serde_json::from_slice::<Value>(line) else {
            self.seen.broken += 1;
            return Vec::new();
        };
        self.seen.lines += 1;
        if let Some(session) = text(&line["session_id"]) {
            self.seen.session = Some(session.into());
        }
        let at = self.moment(&line, heard);
        let mut out = Vec::new();
        match (line["type"].as_str().unwrap_or_default(), line["subtype"].as_str().unwrap_or_default()) {
            ("stream_event", _) => self.piece(&line, at, &mut out),
            ("assistant", _) => self.assistant(&line, at, &mut out),
            ("user", _) => self.user(&line, at, &mut out),
            ("result", _) => self.result(&line, at, &mut out),
            ("rate_limit_event", _) => self.limit(&line, at, &mut out),
            ("system", kind) => self.system(kind, &line, at, &mut out),
            (kind, _) => self.unknown(kind),
        }
        out
    }

    /// There are no more lines.
    pub fn finish(&mut self) -> Vec<Event> {
        let mut out = Vec::new();
        // An answer that never ended is an answer that began.
        self.let_go(&mut out);
        self.coming = None;
        out
    }

    fn unknown(&mut self, kind: &str) {
        let kind = if kind.is_empty() || kind.len() > 60 { "?" } else { kind };
        if self.seen.unknown.len() < 100 || self.seen.unknown.contains_key(kind) {
            *self.seen.unknown.entry(kind.to_owned()).or_default() += 1;
        }
    }

    /// When it happened, if the line says it, and if not when we heard of it.
    fn moment(&mut self, line: &Value, heard: Stamp) -> Stamp {
        let said = ["written_at", "timestamp"].iter().find_map(|name| line[*name].as_str()?.parse::<Timestamp>().ok());
        match self.time {
            Time::Live => {
                let said = said.map(|utc| Anchor(heard).at(utc)).filter(|said| said.mono_ns <= heard.mono_ns);
                // Who says that something of now happened an hour ago has another clock.
                said.filter(|said| between(*said, heard) < 3_600_000.0).unwrap_or(heard)
            }
            Time::Saved => {
                // Its first time is now on the monotonic clock: that of then may be of another start of the machine.
                let at = said.map(|utc| self.anchor.get_or_insert(Anchor(Stamp { utc, ..heard })).at(utc));
                let at = at.or(self.last).unwrap_or(heard);
                self.last = Some(at);
                at
            }
        }
    }

    fn names(&self) -> Names {
        Names { session: self.seen.session.as_ref().map(ToString::to_string), ..Names::default() }
    }

    /// Whose line it is. Older versions only say which use of a tool launched the agent.
    fn agent_of(&self, line: &Value) -> Option<String> {
        let launched = || self.launched.get(line["parent_tool_use_id"].as_str()?).cloned();
        text(&line["agent_id"]).or_else(launched).or_else(|| text(&line["parent_tool_use_id"]))
    }

    fn piece(&mut self, line: &Value, at: Stamp, out: &mut Vec<Event>) {
        self.seen.pieces = true;
        let event = &line["event"];
        match event["type"].as_str().unwrap_or_default() {
            "message_start" => {
                self.let_go(out);
                let message = &event["message"];
                let ttft_ms = line["ttft_ms"].as_f64();
                let started = self.asking.take().unwrap_or_else(|| before(at, ttft_ms.unwrap_or(0.0)));
                let model = name(&message["model"]);
                let mut coming = Coming {
                    started,
                    ttft_ms,
                    model: model.clone(),
                    request: None,
                    usage: usage(&message["usage"]),
                    speed: name(&message["usage"]["speed"]),
                    stop_reason: None,
                    held: Vec::new(),
                };
                let names = self.names();
                coming.held.push(names.event(started, Source::Cli, Body::RequestStarted { model }));
                coming.held.push(names.event(at, Source::Cli, Body::RequestFirstEvent));
                self.coming = Some(coming);
            }
            "content_block_delta" => {
                let delta = &event["delta"];
                let (of, words) = match delta["type"].as_str().unwrap_or_default() {
                    "text_delta" => (ChunkOf::Text, &delta["text"]),
                    "thinking_delta" => (ChunkOf::Thinking, &delta["thinking"]),
                    "input_json_delta" => (ChunkOf::ToolInput, &delta["partial_json"]),
                    _ => (ChunkOf::Other, &Value::Null),
                };
                let bytes = words.as_str().map_or(0, str::len) as u64;
                if of != ChunkOf::Other {
                    self.of_coming(at, Body::StreamChunk { of, bytes }, out);
                }
            }
            "message_delta" => {
                if let Some(coming) = &mut self.coming {
                    coming.stop_reason = name(&event["delta"]["stop_reason"]);
                    let last = &event["usage"];
                    if last["output_tokens"].is_u64() {
                        // Some servers only say here what was written.
                        let first = coming.usage;
                        coming.usage = usage(last);
                        if last["input_tokens"].is_null() {
                            coming.usage = Usage { output: coming.usage.output, ..first };
                        }
                    }
                }
            }
            "message_stop" => {
                // Whoever made up this ending says so. The failure comes in a line of its own.
                if !line["abandoned_blocks"].is_null() {
                    return;
                }
                let Some(coming) = &self.coming else { return };
                let finished = RequestFinished {
                    model: coming.model.clone(),
                    usage: coming.usage,
                    stop_reason: coming.stop_reason.clone(),
                    duration_ms: Some(between(coming.started, at)),
                    ttft_ms: coming.ttft_ms,
                    speed: coming.speed.clone(),
                    ..Default::default()
                };
                self.of_coming(at, Body::RequestFinished(finished), out);
                self.let_go(out);
                self.coming = None;
            }
            "content_block_start" | "content_block_stop" | "ping" | "error" => {}
            other => self.unknown(&format!("stream_event/{other}")),
        }
    }

    /// Something of the answer that is coming. It waits if nobody has said the name of the request.
    fn of_coming(&mut self, at: Stamp, body: Body, out: &mut Vec<Event>) {
        let mut names = self.names();
        let Some(coming) = &mut self.coming else { return };
        names.request.clone_from(&coming.request);
        let event = names.event(at, Source::Cli, body);
        if coming.request.is_some() || coming.held.len() >= MOST { out.push(event) } else { coming.held.push(event) }
    }

    /// Lets go what was waiting, with the name of the request if somebody has said it.
    fn let_go(&mut self, out: &mut Vec<Event>) {
        let Some(coming) = &mut self.coming else { return };
        let request = coming.request.as_deref().map(lab_core::RequestId::from);
        out.extend(coming.held.drain(..).map(|mut event| {
            event.request_id.clone_from(&request);
            event
        }));
    }

    fn assistant(&mut self, line: &Value, at: Stamp, out: &mut Vec<Event>) {
        let agent = self.agent_of(line);
        let request = text(&line["request_id"]);
        if agent.is_none() {
            match &mut self.coming {
                Some(coming) if coming.request.is_none() && request.is_some() => {
                    coming.request.clone_from(&request);
                    self.let_go(out);
                }
                // There are no pieces, so nobody will say when this one began to come.
                None => self.asking = None,
                _ => {}
            }
        }
        let names = Names { agent: agent.clone(), request, ..self.names() };
        if let Some(error) = name(&line["error"]) {
            // The provider did answer, and the request that ended with it has said so.
            let refused = line["message"]["stop_reason"] == "refusal";
            let answered = refused || error == "max_output_tokens";
            if agent.is_none() {
                let closer = name(&line["api_error"]).unwrap_or_else(|| error.clone());
                self.error = Some(if refused { "refusal".to_owned() } else { closer });
            }
            if !answered {
                let status = status_of(line);
                let failed = RequestFailed { status, error: Some(error), last: true, ..Default::default() };
                out.push(names.event(at, Source::Cli, Body::RequestFailed(failed)));
            }
        }
        for block in line["message"]["content"].as_array().into_iter().flatten() {
            if block["type"] != "tool_use" {
                continue;
            }
            let (Some(id), Some(tool)) = (text(&block["id"]), name(&block["name"])) else { continue };
            let body = Body::ToolStarted {
                tool: tool.clone(),
                mcp_server: mcp_server(&tool),
                input: Some(seal(self.sealer.as_ref(), &block["input"])),
            };
            out.push(Names { tool: Some(id.clone()), ..names.clone() }.event(at, Source::Cli, body));
            remember(&mut self.tools, id, (tool, agent.clone()));
        }
    }

    fn user(&mut self, line: &Value, at: Stamp, out: &mut Vec<Event>) {
        let agent = self.agent_of(line);
        let metas = line["tool_result_meta"].as_array();
        for block in line["message"]["content"].as_array().into_iter().flatten() {
            if block["type"] != "tool_result" {
                continue;
            }
            let Some(id) = text(&block["tool_use_id"]) else { continue };
            let known = self.tools.remove(&id);
            let names = Names {
                agent: agent.clone().or_else(|| known.as_ref().and_then(|(_, agent)| agent.clone())),
                tool: Some(id.clone()),
                ..self.names()
            };
            // Without its beginning, all that we know of it is that it ended.
            let tool = known.map_or_else(|| "?".to_owned(), |(tool, _)| tool);
            let meta = metas.into_iter().flatten().find(|meta| meta["id"] == id.as_str());
            if let Some(decision) = meta.map(|meta| &meta["permission_decision"]).filter(|said| said.is_object()) {
                let body = Body::PermissionAnswered {
                    tool: tool.clone(),
                    allowed: decision["decision"] == "accept",
                    // `config` is whatever nobody was asked about, and there it says why.
                    by: name(&decision["reason_type"])
                        .filter(|_| decision["source"] == "config")
                        .or_else(|| name(&decision["source"])),
                    waited_ms: None,
                };
                out.push(names.event(at, Source::Cli, body));
            }
            let failed = block["is_error"].as_bool().unwrap_or(false);
            let body = Body::ToolFinished {
                exit_code: if failed { exit_code(&tool, &block["content"]) } else { None },
                tool,
                ok: Some(!failed),
                duration_ms: None,
                output: Some(seal_answer(self.sealer.as_ref(), &block["content"])),
            };
            out.push(names.event(at, Source::Cli, body));
            self.agent_came_back(&id, &line["tool_use_result"], at, out);
        }
    }

    /// An agent for which whoever launched it waited has ended when the tool does.
    fn agent_came_back(&mut self, tool_use: &str, result: &Value, at: Stamp, out: &mut Vec<Event>) {
        let Some(agent) = text(&result["agentId"]).or_else(|| self.launched.get(tool_use).cloned()) else { return };
        if result["isAsync"] == true || result["status"] == "async_launched" {
            return;
        }
        let Some(kind) = self.agents.remove(&agent) else { return };
        let names = Names { agent: Some(agent), tool: Some(tool_use.to_owned()), ..self.names() };
        let body = Body::AgentFinished {
            agent_type: name(&result["agentType"]).or(kind),
            ok: result["status"].as_str().map(|status| status == "completed"),
            duration_ms: result["totalDurationMs"].as_f64(),
            tool_uses: result["totalToolUseCount"].as_u64(),
            tokens: result["totalTokens"].as_u64(),
        };
        out.push(names.event(at, Source::Cli, body));
    }

    fn result(&mut self, line: &Value, at: Stamp, out: &mut Vec<Event>) {
        let failed = line["is_error"].as_bool().unwrap_or(false) || line["subtype"] != "success";
        let status = status_of(line);
        let error = self.error.take().filter(|_| failed);
        // What is `success` and failed says what it was in other fields.
        let ended = name(&line["terminal_reason"]).filter(|_| !failed || line["subtype"] == "success");
        let reason = ended.or_else(|| name(&line["subtype"])).map(|mut reason| {
            reason.extend(error.map(|error| format!(": {error}")));
            reason.extend(status.filter(|_| failed).map(|status| format!(" ({status})")));
            reason
        });
        self.fast(line, at, out);
        self.seen.turns.push(Turn {
            at,
            ok: !failed,
            reason: reason.clone(),
            notification: line["origin"]["kind"] == "task-notification",
        });
        let body = Body::SessionFinished(SessionFinished {
            ok: Some(!failed),
            reason,
            duration_ms: line["duration_ms"].as_f64(),
            api_ms: line["duration_api_ms"].as_f64(),
            turns: line["num_turns"].as_u64(),
            // `usage` is only of this turn and of the main agent.
            usage: total(&line["modelUsage"]),
            thinking_tokens: thinking(&line["modelUsage"]),
            cost_usd: line["total_cost_usd"].as_f64(),
            denials: count(&line["permission_denials"]),
            by_itself: line["origin"]["kind"] == "task-notification",
        });
        out.push(self.names().event(at, Source::Cli, body));
    }

    fn fast(&mut self, line: &Value, at: Stamp, out: &mut Vec<Event>) {
        if line["fast_mode_state"].as_str().is_some_and(|state| state != "off") && !self.seen.fast {
            self.seen.fast = true;
            let text = "fast mode is on, so this run cannot be compared with others".to_owned();
            out.push(self.names().event(at, Source::Cli, Body::Note { text }));
        }
    }

    fn limit(&mut self, line: &Value, at: Stamp, out: &mut Vec<Event>) {
        let info = &line["rate_limit_info"];
        let windows = info["unifiedWindows"].as_object();
        let limit = name(either(info, "rateLimitType", "rate_limit_type"));
        // When nothing more goes through, only the window itself says how much of it is used.
        let own = limit.as_ref().and_then(|limit| windows?.get(limit)).unwrap_or(&Value::Null);
        let mut say = |limit: Option<String>, status: &Value, used: Option<f64>, resets_at: Option<i64>| {
            let body = Body::RateLimit { limit, status: name(status), used, resets_at };
            out.push(self.names().event(at, Source::Cli, body));
        };
        let used = info["utilization"].as_f64().or(own["utilization"].as_f64());
        say(limit.clone(), &info["status"], used, either(info, "resetsAt", "resets_at").as_i64());
        // It speaks of the limit that is nearest, and says how the others are too.
        let others = windows.into_iter().flatten().filter(|(other, _)| Some(*other) != limit.as_ref());
        for (other, window) in others.take(MOST_LIMITS) {
            let other = name(&Value::from(other.as_str()));
            say(other, &window["status"], window["utilization"].as_f64(), window["resetsAt"].as_i64());
        }
    }

    fn system(&mut self, kind: &str, line: &Value, at: Stamp, out: &mut Vec<Event>) {
        let names = Names { agent: self.agent_of(line), tool: text(&line["tool_use_id"]), ..self.names() };
        let mut say = |names: &Names, at: Stamp, body: Body| out.push(names.event(at, Source::Cli, body));
        match kind {
            "init" => {
                // It comes again with each turn.
                if self.seen.version.is_some() {
                    return;
                }
                self.seen.version = Some(name(&line["claude_code_version"]).unwrap_or_default());
                self.seen.model = name(&line["model"]);
                let started = SessionStarted {
                    claude_version: self.seen.version.clone().filter(|version| !version.is_empty()),
                    model: self.seen.model.clone(),
                    effort: name(&line["effort"]),
                    permission_mode: name(&line["permissionMode"]),
                    start: None,
                    tools: count(&line["tools"]),
                    tool_names: tool_names(&line["tools"]),
                    mcp_servers: count(&line["mcp_servers"]),
                    skills: count(&line["skills"]),
                    agents: count(&line["agents"]),
                    plugins: count(&line["plugins"]),
                    plugin_names: plugin_names(&line["plugins"]),
                    plugin_errors: count(&line["plugin_errors"]),
                };
                say(&names, at, Body::SessionStarted(started));
                for server in line["mcp_servers"].as_array().into_iter().flatten() {
                    let status = name(&server["status"]).unwrap_or_else(|| "?".to_owned());
                    let server = name(&server["name"]);
                    say(&names, at, Body::McpConnection { server, status, transport: None, duration_ms: None });
                }
                self.fast(line, at, out);
            }
            "status" => match line["status"].as_str() {
                Some("requesting") => self.asking = Some(at),
                Some("compacting") => say(&names, at, Body::CompactionStarted { trigger: None }),
                // One that goes well has a line of its own.
                _ if line["compact_result"] == "failed" => {
                    let body = Body::CompactionFinished {
                        trigger: None,
                        tokens_before: None,
                        tokens_after: None,
                        duration_ms: None,
                        ok: Some(false),
                    };
                    say(&names, at, body);
                }
                _ => {}
            },
            "api_retry" => self.retry(line, &names, at, out),
            "compact_boundary" => {
                let about = &line["compact_metadata"];
                let body = Body::CompactionFinished {
                    trigger: name(&about["trigger"]),
                    tokens_before: about["pre_tokens"].as_u64(),
                    tokens_after: about["post_tokens"].as_u64(),
                    duration_ms: about["duration_ms"].as_f64(),
                    ok: Some(true),
                };
                say(&names, at, body);
            }
            "model_refusal_fallback" => {
                let model = |field: &str| name(&line[field]).unwrap_or_else(|| "?".to_owned());
                let (from, to) = (model("original_model"), model("fallback_model"));
                say(&names, at, Body::Note { text: format!("{from} refused, and {to} goes on in its place") });
            }
            "permission_denied" => {
                let tool = name(&line["tool_name"]).unwrap_or_else(|| "?".to_owned());
                let by = name(&line["decision_reason_type"]);
                say(&names, at, Body::PermissionAnswered { tool, allowed: false, by, waited_ms: None });
            }
            "hook_started" => {
                let Some(hook_event) = name(&line["hook_event"]) else { return };
                if let Some(id) = text(&line["hook_id"]) {
                    remember(&mut self.hooks, id, at);
                }
                say(&names, at, Body::HookStarted { hook_event, name: name(&line["hook_name"]) });
            }
            "hook_response" => {
                let Some(hook_event) = name(&line["hook_event"]) else { return };
                let started = line["hook_id"].as_str().and_then(|id| self.hooks.remove(id));
                let body = Body::HookFinished {
                    hook_event,
                    name: name(&line["hook_name"]),
                    duration_ms: started.map(|started| between(started, at)),
                    ok: line["outcome"].as_str().map(|outcome| outcome == "success"),
                    blocked: line["exit_code"].as_i64().map(|code| code == 2),
                };
                say(&names, at, body);
            }
            "task_started" => {
                let Some(id) = agent_of_task(line) else { return };
                let kind = name(&line["subagent_type"]);
                // The names are those of the agent, and not of whoever launched it.
                let parent = names.tool.as_ref().and_then(|tool| self.tools.get(tool)).and_then(|(_, by)| by.clone());
                if let Some(tool) = names.tool.clone() {
                    remember(&mut self.launched, tool, id.clone());
                }
                remember(&mut self.agents, id.clone(), kind.clone());
                let body = Body::AgentStarted { agent_type: kind, background: line["is_backgrounded"].as_bool() };
                say(&Names { agent: Some(id), parent, ..names }, at, body);
            }
            "task_updated" => {
                let id = text(&line["task_id"]).filter(|id| self.agents.contains_key(id));
                let end = line["patch"]["end_time"].as_u64().and_then(|ms| ms.checked_mul(1_000_000));
                if let (Some(id), Some(end)) = (id, end) {
                    // To the millisecond. The line itself is written a little later.
                    let anchor = match self.time {
                        Time::Saved => self.anchor.unwrap_or(Anchor(at)),
                        Time::Live => Anchor(at),
                    };
                    let end = anchor.at_nanos(end).filter(|end| between(*end, at) < 60_000.0);
                    remember(&mut self.ended, id, end.unwrap_or(at));
                }
            }
            "task_notification" => {
                let Some(id) = text(&line["task_id"]) else { return };
                let end = self.ended.remove(&id).unwrap_or(at);
                let Some(kind) = self.agents.remove(&id) else { return };
                let about = &line["usage"];
                let body = Body::AgentFinished {
                    agent_type: kind,
                    ok: line["status"].as_str().map(|status| status == "completed"),
                    duration_ms: about["duration_ms"].as_f64(),
                    tool_uses: about["tool_uses"].as_u64(),
                    tokens: about["total_tokens"].as_u64(),
                };
                say(&Names { agent: Some(id), ..names }, end, body);
            }
            // They say nothing that is not somewhere else, or nothing about time.
            "task_progress"
            | "background_tasks_changed"
            | "thinking_tokens"
            | "ui_invalidate"
            | "hook_progress"
            | "informational"
            | "notification"
            | "session_state_changed"
            | "files_persisted"
            | "commands_changed"
            | "tool_use_summary"
            | "plugin_install"
            | "local_command_output"
            | "memory_recall"
            | "model_refusal_no_fallback"
            | "auth_status" => {}
            other => self.unknown(&format!("system/{other}")),
        }
    }

    /// A try failed, and there will be another one.
    fn retry(&mut self, line: &Value, names: &Names, at: Stamp, out: &mut Vec<Event>) {
        let main = names.agent.is_none();
        let mut names = Names { tool: None, ..names.clone() };
        if main {
            self.let_go(out);
            match (self.coming.take(), self.asking) {
                (Some(coming), _) => names.request = coming.request,
                (None, Some(asking)) => {
                    let model = self.seen.model.clone();
                    out.push(names.event(asking, Source::Cli, Body::RequestStarted { model }));
                }
                (None, None) => {}
            }
        }
        let wait = line["retry_delay_ms"].as_f64();
        let failed = RequestFailed {
            model: None,
            status: line["error_status"].as_u64().and_then(|status| u16::try_from(status).ok()),
            error: name(&line["error"]),
            attempt: line["attempt"].as_u64().and_then(|attempt| u32::try_from(attempt).ok()),
            retry_in_ms: wait,
            last: false,
        };
        out.push(names.event(at, Source::Cli, Body::RequestFailed(failed)));
        if main {
            // Nobody says when the next try leaves. This is when it said that it would.
            self.asking = Some(at.plus(duration(wait.unwrap_or(0.0))));
        }
    }
}

/// The agent that a task is, if it is one. Commands of the background are tasks too.
fn agent_of_task(line: &Value) -> Option<String> {
    let kind = line["task_type"].as_str().unwrap_or("local_agent");
    kind.contains("agent").then(|| text(&line["task_id"])).flatten()
}
