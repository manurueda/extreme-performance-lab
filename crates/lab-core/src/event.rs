//! Something that happened, as one line of JSON.
//!
//! The same moment can be seen from several places: the stream that Claude Code prints, its hooks, its telemetry, the
//! harness, the machine. Each of them writes what it saw as an [`Event`] of its own, with its [`Source`], and nobody
//! merges anything here. Whoever reads decides whom to believe about what ([`Source::trust`] is our order).
//!
//! ```
//! use lab_core::{event::*, clock::*};
//! let event = Event::new(ManualClock::new().now(), Source::Harness, Body::PromptSent);
//! assert_eq!(
//!     serde_json::to_string(&event).unwrap(),
//!     r#"{"v":1,"mono_ns":1000000000,"utc":"2026-12-24T00:00:00Z","source":"harness","kind":"prompt_sent"}"#
//! );
//! ```

use crate::clock::Stamp;
use crate::id::{AgentId, HostId, RequestId, RunId, SessionId, ToolCallId};
use crate::observed::Observed;
use crate::private::Sealed;
use crate::run::Outcome;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The version of the lines that we write. A reader takes older ones, and stops at newer ones.
pub const VERSION: u32 = 1;

/// Something that happened. Names that the source does not give are not there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    /// The version of the line: [`VERSION`].
    pub v: u32,
    /// When, on both clocks. If the source says when it happened, that. If not, when we heard of it.
    #[serde(flatten)]
    pub at: Stamp,
    /// Who saw it.
    pub source: Source,
    /// Of which run of ours.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
    /// In which session of Claude Code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<SessionId>,
    /// By which subagent. Nothing means the main one, or that the source does not say: see [`Event::main_agent`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<AgentId>,
    /// Who launched that subagent, if it was another subagent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<AgentId>,
    /// In which request to the model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<RequestId>,
    /// In which use of a tool. For an agent, the one that launched it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<ToolCallId>,
    /// On which computer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_id: Option<HostId>,
    /// What happened.
    #[serde(flatten)]
    pub body: Body,
}

impl Event {
    /// Something that happened then, with no names yet.
    pub fn new(at: Stamp, source: Source, body: Body) -> Self {
        Self {
            v: VERSION,
            at,
            source,
            run_id: None,
            session_id: None,
            agent_id: None,
            parent_id: None,
            request_id: None,
            tool_call_id: None,
            host_id: None,
            body,
        }
    }

    /// Whether it is about the main agent. Only good for sources that name subagents.
    pub fn main_agent(&self) -> bool {
        self.agent_id.is_none()
    }
}

/// Who saw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// Our harness, about what it did itself.
    Harness,
    /// The stream of JSON that Claude Code prints.
    Cli,
    /// A hook of Claude Code, while it waits for us.
    Hook,
    /// The telemetry that Claude Code sends (OpenTelemetry).
    Otel,
    /// The transcript that Claude Code keeps on disk.
    Transcript,
    /// The simulated provider, about what it was asked and what it answered.
    Sim,
    /// The operating system.
    Host,
    /// The queue for builds.
    Resources,
}

impl Source {
    /// Whom we believe about *when* something happened inside Claude Code, when several say it. The highest wins.
    ///
    /// The telemetry comes with the times of Claude Code itself. A hook runs at the moment, plus what it takes to start a
    /// program. A line of the stream is timed when it reaches us.
    pub fn trust(self) -> u8 {
        match self {
            Self::Harness | Self::Host | Self::Resources | Self::Sim => 4,
            Self::Otel => 3,
            Self::Hook => 2,
            Self::Cli => 1,
            Self::Transcript => 0,
        }
    }
}

/// What happened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Body {
    // --- The harness, about a run.
    /// A run begins. Before anything that is measured.
    RunStarted(RunStarted),
    /// t0: Claude Code has the task.
    PromptSent,
    /// Claude Code says for the first time that it has finished.
    FirstDelivery,
    /// Claude Code is told what its checks said, and goes on.
    SentBack {
        /// How many times, with this one.
        round: u32,
    },
    /// In a long session, Claude Code gets the next piece of work.
    PieceStarted {
        /// Which one, from 1.
        number: u32,
        /// The task.
        task: crate::TaskId,
    },
    /// That piece has been checked, or its time is over.
    PieceFinished {
        /// Which one, from 1.
        number: u32,
        /// How it ended.
        outcome: Outcome,
    },
    /// In a long session, we stopped Claude Code because the experiment says so, or because the lab stopped too.
    Cut {
        /// Whether the experiment said it.
        planned: bool,
    },
    /// One of the checks that decide whether the task is done.
    CheckStarted {
        /// Its name in the task.
        check: String,
    },
    /// How that check ended.
    CheckFinished {
        /// Its name in the task.
        check: String,
        /// Whether the work passes it.
        passed: bool,
        /// What its program ended with. Nothing if it was stopped.
        exit_code: Option<i32>,
    },
    /// t1, if the outcome is that the work was accepted.
    RunFinished {
        /// How it ended.
        outcome: Outcome,
    },

    // --- Claude Code: session, agents, requests, tools.
    /// A session begins.
    SessionStarted(SessionStarted),
    /// A session ends.
    SessionFinished(SessionFinished),
    /// An agent was launched. The main one is not told.
    AgentStarted {
        /// What Claude Code calls this type of agent.
        agent_type: Option<String>,
        /// Whether whoever launched it goes on meanwhile.
        background: Option<bool>,
    },
    /// That agent has ended.
    AgentFinished {
        /// What Claude Code calls this type of agent.
        agent_type: Option<String>,
        /// Whether it ended well.
        ok: Option<bool>,
        /// How long it took, if the source says so.
        duration_ms: Option<f64>,
        /// How many tools it used.
        tool_uses: Option<u64>,
        /// The tokens that the source counts for it. Read what the source means by that before adding them up.
        tokens: Option<u64>,
    },
    /// A request to the model leaves.
    RequestStarted {
        /// The model that was asked.
        model: Option<String>,
    },
    /// The first event of its answer arrives. It comes a little before the first token.
    RequestFirstEvent,
    /// A piece of the answer. It is not one token: nobody says how many there are in it.
    StreamChunk {
        /// What it is a piece of.
        of: ChunkOf,
        /// How large it is, in bytes of text.
        bytes: u64,
    },
    /// The answer is complete.
    RequestFinished(RequestFinished),
    /// A request failed, for good or to be tried again.
    RequestFailed(RequestFailed),
    /// A tool begins.
    ToolStarted {
        /// The name of the tool.
        tool: String,
        /// The MCP server that has it, if it is not one of Claude Code's.
        mcp_server: Option<String>,
        /// What it was asked.
        input: Option<Sealed>,
    },
    /// That tool has ended.
    ToolFinished {
        /// The name of the tool.
        tool: String,
        /// Whether it worked.
        ok: Option<bool>,
        /// How long it took, if the source says so.
        duration_ms: Option<f64>,
        /// What it answered.
        output: Option<Sealed>,
        /// What the command ended with, if the tool is one that runs a command and somebody says it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exit_code: Option<Observed<i32>>,
    },
    /// Somebody has to say whether a tool may run.
    PermissionAsked {
        /// The name of the tool.
        tool: String,
    },
    /// Somebody, or a rule, has said it.
    PermissionAnswered {
        /// The name of the tool.
        tool: String,
        /// Whether it may.
        allowed: bool,
        /// Who decided, as the source calls it: a rule, a hook, a person.
        by: Option<String>,
        /// How long the tool waited, if the source says so.
        waited_ms: Option<f64>,
    },
    /// The hooks for something begin.
    HookStarted {
        /// What they are for, such as `PreToolUse`.
        hook_event: String,
        /// Which ones, if the source says so.
        name: Option<String>,
    },
    /// The hooks for something have ended.
    HookFinished {
        /// What they are for, such as `PreToolUse`.
        hook_event: String,
        /// Which ones, if the source says so.
        name: Option<String>,
        /// How long they took.
        duration_ms: Option<f64>,
        /// Whether all of them ended well.
        ok: Option<bool>,
        /// Whether one of them stopped what was going to happen.
        blocked: Option<bool>,
    },
    /// The conversation is about to be summarised to make room.
    CompactionStarted {
        /// `auto` or `manual`.
        trigger: Option<String>,
    },
    /// It has been summarised, or could not be.
    CompactionFinished {
        /// `auto` or `manual`.
        trigger: Option<String>,
        /// How many tokens there were, more or less.
        tokens_before: Option<u64>,
        /// How many there are, more or less.
        tokens_after: Option<u64>,
        /// How long it took.
        duration_ms: Option<f64>,
        /// Whether there is a summary at last. Nothing if the source only tells of those that went well.
        ok: Option<bool>,
    },
    /// What the provider says of the limits of the account.
    RateLimit {
        /// Which limit, as the source calls it.
        limit: Option<String>,
        /// Whether requests go through, as the source calls it.
        status: Option<String>,
        /// How much of it is used, from 0 to 1.
        used: Option<f64>,
        /// When it starts again, in seconds since 1970.
        resets_at: Option<i64>,
    },
    /// An MCP server is there, or is not.
    McpConnection {
        /// Its name. Nothing if the source hides it.
        server: Option<String>,
        /// `connected`, `failed` or `disconnected`.
        status: String,
        /// `stdio`, `http`, …
        transport: Option<String>,
        /// How long it took to connect.
        duration_ms: Option<f64>,
    },

    // --- The machine.
    /// How the whole machine is.
    HostSample(HostSample),
    /// How one program is, with all that it has started.
    ProcessSample(ProcessSample),

    // --- The queue for builds.
    /// A build asks for its turn.
    BuildQueued {
        /// Its number in the queue.
        ticket: u64,
        /// What it is, such as `cargo build`.
        label: String,
    },
    /// It has its turn.
    BuildStarted {
        /// Its number in the queue.
        ticket: u64,
        /// What it is.
        label: String,
        /// How many processors it may use.
        cpus: u32,
        /// How much memory it said that it needs.
        memory_bytes: u64,
    },
    /// It has ended, and somebody else can go on.
    BuildFinished {
        /// Its number in the queue.
        ticket: u64,
        /// What it is.
        label: String,
        /// What it ended with. Nothing if it was stopped.
        exit_code: Option<i32>,
    },

    // --- What comes whole.
    /// A span of OpenTelemetry, as it came, without what is private.
    Span(Span),
    /// A number of OpenTelemetry, as it came.
    Metric(Metric),
    /// Something for whoever reads the events. Never a prompt or an answer.
    Note {
        /// The words.
        text: String,
    },
    /// Something that this version does not know. Whoever reads skips it, and says so.
    #[serde(other)]
    Unknown,
}

/// What a run is, said at its beginning.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunStarted {
    /// Of which experiment, if it is of one.
    pub experiment: Option<crate::ExperimentId>,
    /// The arm of the experiment.
    pub arm: Option<String>,
    /// The task.
    pub task: Option<crate::TaskId>,
    /// What belongs together: runs of one block are close in time.
    pub block: Option<u32>,
    /// The boot of the machine, because its monotonic clock starts again with each one.
    pub boot: Option<String>,
}

/// What Claude Code says of a session when it begins.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionStarted {
    /// The version of Claude Code.
    pub claude_version: Option<String>,
    /// The model.
    pub model: Option<String>,
    /// The effort.
    pub effort: Option<String>,
    /// The mode of the permissions.
    pub permission_mode: Option<String>,
    /// Whether it is new, resumed, …
    pub start: Option<String>,
    /// How many tools it has.
    pub tools: Option<u64>,
    /// Their names, if the source says them: not more than some hundreds, and none that is very long. One of MCP has its
    /// server in it, `mcp__server__tool`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tool_names: Vec<String>,
    /// How many MCP servers it has.
    pub mcp_servers: Option<u64>,
    /// How many skills it has.
    pub skills: Option<u64>,
    /// How many types of agents it has.
    pub agents: Option<u64>,
    /// How many plugins it has.
    pub plugins: Option<u64>,
    /// Their names, without those that Claude Code brings. Only if the source says them all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin_names: Option<Vec<String>>,
    /// How many things of its plugins could not be loaded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin_errors: Option<u64>,
}

/// What Claude Code says of a session at its end.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionFinished {
    /// Whether it says that it went well. That is its opinion, and the checks of the task have theirs.
    pub ok: Option<bool>,
    /// How it ended, as the source calls it.
    pub reason: Option<String>,
    /// How long it took.
    pub duration_ms: Option<f64>,
    /// How much of that it spent waiting for the provider.
    pub api_ms: Option<f64>,
    /// How many turns.
    pub turns: Option<u64>,
    /// All the tokens.
    pub usage: Option<Usage>,
    /// How many of those that it wrote were reasoning, if the source counts them apart. They are in `usage` too.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thinking_tokens: Option<u64>,
    /// What it cost, as Claude Code estimates it.
    pub cost_usd: Option<f64>,
    /// How many times a tool was not allowed.
    pub denials: Option<u64>,
    /// Whether nobody had asked for this turn: Claude Code told itself that something of the background had ended.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub by_itself: bool,
}

/// What a complete answer of the model brings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RequestFinished {
    /// The model that answered.
    pub model: Option<String>,
    /// The tokens.
    pub usage: Usage,
    /// Why it stopped: `end_turn`, `tool_use`, …
    pub stop_reason: Option<String>,
    /// How long it took, with every try.
    pub duration_ms: Option<f64>,
    /// How long until the first event of the answer.
    pub ttft_ms: Option<f64>,
    /// `normal` or `fast`. Every run of the lab is `normal`.
    pub speed: Option<String>,
    /// The effort that was asked for.
    pub effort: Option<String>,
    /// How many tries it took.
    pub attempts: Option<u32>,
    /// What it cost, as Claude Code estimates it.
    pub cost_usd: Option<f64>,
    /// Who asked, as Claude Code calls it: the main thread, a subagent, something of its own.
    pub query_source: Option<String>,
}

/// A request that failed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RequestFailed {
    /// The model that was asked.
    pub model: Option<String>,
    /// The status of HTTP, such as 429 or 529. Nothing if there was no answer.
    pub status: Option<u16>,
    /// What kind of failure it was, as the source calls it. Never the whole message.
    pub error: Option<String>,
    /// How many tries there had been, with this one.
    pub attempt: Option<u32>,
    /// How long until the next try. Nothing if there is none.
    pub retry_in_ms: Option<f64>,
    /// Whether nobody will try again.
    #[serde(rename = "final")]
    pub last: bool,
}

/// What a piece of an answer is a piece of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChunkOf {
    /// The answer that people read.
    Text,
    /// The reasoning, when it is shown.
    Thinking,
    /// What a tool is asked.
    ToolInput,
    /// Something else.
    Other,
}

/// Tokens, as the provider counts them. The four are disjoint: what came from the cache is not in `input`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Usage {
    /// Read by the model without any help from the cache.
    pub input: u64,
    /// Written by the model, reasoning included.
    pub output: u64,
    /// Read from the cache.
    pub cache_read: u64,
    /// Written to the cache.
    pub cache_write: u64,
}

impl Usage {
    /// All that the model had in front of it.
    pub fn all_input(&self) -> u64 {
        self.input + self.cache_read + self.cache_write
    }

    /// How much of what it had in front came from the cache, from 0 to 1. Nothing if it had nothing in front.
    pub fn cache_share(&self) -> Option<f64> {
        let all = self.all_input();
        (all > 0).then(|| self.cache_read as f64 / all as f64)
    }
}

impl std::ops::AddAssign for Usage {
    fn add_assign(&mut self, other: Self) {
        self.input += other.input;
        self.output += other.output;
        self.cache_read += other.cache_read;
        self.cache_write += other.cache_write;
    }
}

impl std::iter::Sum for Usage {
    fn sum<I: Iterator<Item = Self>>(all: I) -> Self {
        all.fold(Self::default(), |mut sum, one| {
            sum += one;
            sum
        })
    }
}

/// How the whole machine is. What this machine does not say, or says only to root, is not there.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HostSample {
    /// How busy all the processors are together, from 0 to 1.
    pub cpu: Option<f64>,
    /// How busy the performance cores are, from 0 to 1.
    pub cpu_performance: Option<f64>,
    /// How busy the efficiency cores are, from 0 to 1.
    pub cpu_efficiency: Option<f64>,
    /// How many programs want a processor, on average over the last minute.
    pub load_1m: Option<f64>,
    /// How busy the graphics processor is, from 0 to 1.
    pub gpu: Option<f64>,
    /// Memory that nobody can take back, compressed one included.
    pub memory_used_bytes: Option<u64>,
    /// Memory that is there for whoever asks.
    pub memory_available_bytes: Option<u64>,
    /// Memory that the compressor holds.
    pub memory_compressed_bytes: Option<u64>,
    /// How short of memory the system says it is.
    pub memory_pressure: Option<Pressure>,
    /// Swap in use.
    pub swap_used_bytes: Option<u64>,
    /// Read from the disks since the machine started.
    pub disk_read_bytes: Option<u64>,
    /// Written to the disks since the machine started.
    pub disk_written_bytes: Option<u64>,
    /// How much of the last ten seconds was waiting for a disk, from 0 to 1. On Linux, the share of the time in which some
    /// program waited. A Mac does not say that, so there it is what each operation waited behind others, of all that it
    /// took, as if a disk did one after another: with five there at once on average, 0.8.
    pub disk_waiting: Option<f64>,
    /// Free on the disk where the lab works.
    pub disk_free_bytes: Option<u64>,
    /// How hot it is, as the system says it.
    pub thermal: Option<Thermal>,
    /// The temperature of the processor, in degrees Celsius.
    pub temperature_c: Option<f64>,
    /// What the processors draw, in watts. On a Mac, what the whole machine does.
    pub power_w: Option<f64>,
    /// Whether it runs from its battery.
    pub on_battery: Option<bool>,
}

/// How short of memory the system says it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pressure {
    /// There is enough.
    Normal,
    /// It begins to compress or to swap in earnest.
    Warning,
    /// Programs wait for memory, or are about to be ended.
    Critical,
}

/// How hot the system says it is. Each one is worse than the one before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Thermal {
    /// It runs as fast as it can.
    Nominal,
    /// It is getting warm.
    Fair,
    /// It has slowed down.
    Serious,
    /// It has slowed down a lot.
    Critical,
}

/// How one program is, with all that it has started.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProcessSample {
    /// What the program is for us: `claude`, `profiler`, `terminal`, …
    pub label: String,
    /// The first of its processes.
    pub pid: u32,
    /// How many there are.
    pub processes: u32,
    /// Processor time since they started, theirs and of those that have ended and whom they waited for.
    pub cpu_ms: Option<f64>,
    /// Memory that they have in use now.
    pub rss_bytes: Option<u64>,
    /// Memory that would come back if they ended. On a Mac, what the Activity Monitor shows.
    pub footprint_bytes: Option<u64>,
    /// Read from the disks since they started.
    pub disk_read_bytes: Option<u64>,
    /// Written to the disks since they started.
    pub disk_written_bytes: Option<u64>,
    /// Energy since they started, in millijoules.
    pub energy_mj: Option<f64>,
    /// Pages of memory that had to be brought since they started.
    pub page_faults: Option<u64>,
    /// The same by program: only what is not as in the samples before, so whoever reads keeps the last one of each. When
    /// nobody is there any more, all of them. The processor time of all of them adds up to `cpu_ms`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub programs: Vec<ProgramSample>,
}

/// The name of all the programs together that were too many to tell apart in a [`ProcessSample`].
pub const OTHER_PROGRAMS: &str = "(others)";

/// What all the processes of one name use, of those that a program has started. `name`, `own`, `branch` and `waited_by`
/// tell one from another. The name can be private.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProgramSample {
    /// What the system calls it. Nothing for the time of processes that ended before anybody saw them use it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// It is the program that is followed, once or several times, and nothing that it started.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub own: bool,
    /// What the program itself started, and this is or comes from: a shell, a server. Nothing if nobody saw it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// Without a name, who waited for those processes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waited_by: Option<String>,
    /// How many there are.
    pub processes: u32,
    /// Processor time that they have used, without that of those that they waited for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu_ms: Option<f64>,
    /// Memory that they have in use now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rss_bytes: Option<u64>,
}

/// A span of OpenTelemetry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Span {
    /// Its name, such as `claude_code.llm_request`.
    pub name: String,
    /// The trace that it is in, in hexadecimal.
    pub trace_id: String,
    /// Its own name in the trace, in hexadecimal.
    pub span_id: String,
    /// The span that it is inside of.
    pub parent_span_id: Option<String>,
    /// How long it took. The event says when it began.
    pub duration_ns: u64,
    /// Whether it says that something failed.
    pub failed: bool,
    /// What else it says, without what is private.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attributes: BTreeMap<String, serde_json::Value>,
}

/// A number of OpenTelemetry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Metric {
    /// Its name, such as `claude_code.token.usage`.
    pub name: String,
    /// Its unit, as the source writes it.
    pub unit: Option<String>,
    /// How much.
    pub value: f64,
    /// Whether `value` is what was added since the last time, and not all since the beginning.
    pub delta: bool,
    /// What else it says, without what is private.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attributes: BTreeMap<String, serde_json::Value>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{Clock, ManualClock};

    fn round_trip(body: Body) -> String {
        let mut event = Event::new(ManualClock::new().now(), Source::Otel, body);
        event.session_id = Some("s".into());
        let text = serde_json::to_string(&event).unwrap();
        assert_eq!(serde_json::from_str::<Event>(&text).unwrap(), event, "{text}");
        text
    }

    #[test]
    fn every_kind_of_body_comes_back_as_it_was() {
        round_trip(Body::FirstDelivery);
        round_trip(Body::RequestFinished(RequestFinished {
            usage: Usage { input: 3, output: 5, cache_read: 7, cache_write: 11 },
            ttft_ms: Some(812.5),
            ..Default::default()
        }));
        round_trip(Body::StreamChunk { of: ChunkOf::ToolInput, bytes: 12 });
        round_trip(Body::HostSample(HostSample { thermal: Some(Thermal::Fair), ..Default::default() }));
        let failed =
            round_trip(Body::RequestFailed(RequestFailed { status: Some(429), last: true, ..Default::default() }));
        assert!(failed.contains(r#""final":true"#), "{failed}");
        round_trip(Body::Span(Span {
            name: "claude_code.tool".into(),
            trace_id: "aa".into(),
            span_id: "bb".into(),
            parent_span_id: None,
            duration_ns: 12,
            failed: false,
            attributes: [("tool_name".to_owned(), "Bash".into())].into(),
        }));
    }

    #[test]
    fn a_kind_of_tomorrow_does_not_stop_whoever_reads() {
        let line = r#"{"v":1,"mono_ns":1,"utc":"2026-12-24T00:00:00Z","source":"cli","kind":"telepathy","strength":9}"#;
        assert_eq!(serde_json::from_str::<Event>(line).unwrap().body, Body::Unknown);
    }

    #[test]
    fn the_four_kinds_of_tokens_are_disjoint() {
        let usage: Usage = [Usage { input: 10, output: 1, cache_read: 80, cache_write: 10 }; 2].into_iter().sum();
        assert_eq!(usage.all_input(), 200);
        assert_eq!(usage.cache_share(), Some(0.8));
        assert_eq!(Usage::default().cache_share(), None);
    }

    #[test]
    fn what_measures_itself_is_believed_first() {
        assert!(Source::Otel.trust() > Source::Hook.trust());
        assert!(Source::Hook.trust() > Source::Cli.trust());
        assert!(Source::Cli.trust() > Source::Transcript.trust());
    }
}
