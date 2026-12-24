//! Which servers there are, and what each one has: how it starts, what it says about its tools, and how much of the
//! context of the model that takes.

use crate::client::{Client, Hello, Options, Problem, ms};
use crate::config::{Scope, Server, Transport};
use crate::needs::Needs;
use crate::process::Ending;
use crate::protocol::{Effects, Tool};
use cc_index::estimated_tokens;
use serde::Serialize;
use std::collections::BTreeMap;
use std::time::Instant;

/// How many characters of the instructions of a server the model sees, and of a description when all are in front of it.
pub const SEEN: usize = 4096;
/// How many of a description when the tool is only looked for.
pub const SEEN_LATER: usize = 16_384;

/// A server, as it is written down and as it is.
#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    /// Its name.
    pub name: String,
    /// Where it is written down.
    pub scope: Scope,
    /// In which file.
    pub file: String,
    /// The plugin that brings it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,
    /// Another one with the same name wins.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden_by: Option<Scope>,
    /// `stdio`, `http` or something else.
    pub transport: String,
    /// The command or the address, without what looks like a secret.
    pub how: String,
    /// The names of its variables or headers. Their values are never here.
    pub names: Vec<String>,
    /// Names of variables that are not there and that it needs.
    pub missing: Vec<String>,
    /// What it depends on.
    pub needs: Needs,
    /// The most that a call can take, if somebody has said it.
    pub timeout_ms: Option<u64>,
    /// Whether its tools are always in front of the model.
    pub always_load: Option<bool>,
    /// What came out of starting it. Nothing if nobody allowed that.
    pub looked: Option<Looked>,
    /// Why it could not be looked at, although somebody allowed it.
    pub problem: Option<String>,
}

/// What a server has said.
#[derive(Debug, Clone, Serialize)]
pub struct Looked {
    /// What it says at the beginning.
    #[serde(flatten)]
    pub hello: Hello,
    /// How long its list of tools took.
    pub list_ms: f64,
    /// Its tools.
    pub tools: Vec<ToolEntry>,
    /// How large all its tools are for the model.
    pub tools_bytes: u64,
    /// The same in tokens, more or less.
    pub tools_tokens: u64,
    /// How large its instructions are.
    pub instructions_bytes: u64,
    /// The same in tokens, more or less.
    pub instructions_tokens: u64,
    /// The model does not see the end of them.
    pub instructions_cut: bool,
    /// How many resources it has. Nothing if it does not say that it has any.
    pub resources: Option<u64>,
    /// How many prompts it has.
    pub prompts: Option<u64>,
    /// What was not as the protocol says.
    pub oddities: Vec<String>,
    /// How it ended when it was told.
    pub ending: Option<Ending>,
}

/// One of its tools.
#[derive(Debug, Clone, Serialize)]
pub struct ToolEntry {
    /// Its name.
    pub name: String,
    /// How large it is for the model: name, description and what it takes.
    pub bytes: u64,
    /// The same in tokens, more or less.
    pub tokens: u64,
    /// The model does not see the end of the description if all the tools are in front of it.
    pub description_cut: bool,
    /// What it cannot do without.
    pub required: Vec<String>,
    /// What it says that it does. What it does not say is the worst.
    pub effects: Effects,
    /// Whether it says anything about that.
    pub says_effects: bool,
    /// Whether it says how its answers are.
    pub output_schema: bool,
    /// The whole tool. It is not printed.
    #[serde(skip)]
    pub tool: Tool,
}

impl From<Tool> for ToolEntry {
    fn from(tool: Tool) -> Self {
        let description = tool.description.as_deref().unwrap_or_default();
        Self {
            name: tool.name.clone(),
            bytes: tool.bytes(),
            tokens: estimated_tokens(tool.bytes()),
            description_cut: description.chars().count() > SEEN,
            required: tool.required().into_iter().map(str::to_owned).collect(),
            effects: tool.effects(),
            says_effects: tool.annotations.as_ref().is_some_and(|hints| *hints != crate::protocol::Hints::default()),
            output_schema: tool.output_schema.is_some(),
            tool,
        }
    }
}

impl Entry {
    /// Only what is written down. Nothing is started.
    pub fn of(server: &Server) -> Self {
        let names = match &server.transport {
            Transport::Stdio { env, .. } => env.keys().cloned().collect(),
            Transport::Http { headers, .. } => headers.keys().cloned().collect(),
            Transport::Other { .. } => Vec::new(),
        };
        Self {
            name: server.name.clone(),
            scope: server.scope,
            file: lab_core::private::scrub(&server.file.to_string_lossy()),
            plugin: server.plugin.clone(),
            hidden_by: server.hidden_by,
            transport: server.transport.kind().to_owned(),
            how: server.transport.shown(),
            names,
            missing: server.missing.clone(),
            needs: Needs::of(server),
            timeout_ms: server.timeout.map(|time| u64::try_from(time.as_millis()).unwrap_or(u64::MAX)),
            always_load: server.always_load,
            looked: None,
            problem: None,
        }
    }

    /// The same, and what the server says when it is started. Whoever calls this has the leave of the user for it.
    pub async fn looking(server: &Server, options: &Options) -> Self {
        let mut entry = Self::of(server);
        match look(server, options).await {
            Ok(looked) => entry.looked = Some(looked),
            Err(problem) => entry.problem = Some(problem.to_string()),
        }
        entry
    }
}

/// Starts a server, asks what it has, and ends it. None of its tools is used.
pub async fn look(server: &Server, options: &Options) -> Result<Looked, Problem> {
    let client = Client::connect(server, options).await?;
    let started = Instant::now();
    let tools = client.tools().await;
    let list_ms = ms(started);
    let mut counts = BTreeMap::new();
    let mut oddities = Vec::new();
    for what in ["resources", "prompts"] {
        if client.hello.capabilities.get(what).is_some() {
            match client.list(what).await {
                Ok((all, odd)) => {
                    counts.insert(what, all.len() as u64);
                    oddities.extend(odd);
                }
                Err(problem) => oddities.push(format!("{what}/list: {problem}")),
            }
        }
    }
    let hello = client.hello.clone();
    let heard = client.heard();
    let ending = client.close().await;
    let tools = tools?;
    oddities.extend(tools.oddities);
    oddities.extend(heard.into_iter().map(|(what, times)| format!("{what}: {times}")));
    match ending {
        Some(Ending::Asked) => oddities.push("it did not end with its input, and needed a SIGTERM".to_owned()),
        Some(Ending::Killed) => oddities.push("it did not end until a SIGKILL".to_owned()),
        _ => {}
    }
    let instructions = hello.instructions.clone().unwrap_or_default();
    let tools: Vec<ToolEntry> = tools.tools.into_iter().map(ToolEntry::from).collect();
    let tools_bytes = tools.iter().map(|tool| tool.bytes).sum();
    Ok(Looked {
        list_ms,
        tools_bytes,
        tools_tokens: estimated_tokens(tools_bytes),
        tools,
        instructions_bytes: instructions.len() as u64,
        instructions_tokens: estimated_tokens(instructions.len() as u64),
        instructions_cut: instructions.chars().count() > SEEN,
        resources: counts.get("resources").copied(),
        prompts: counts.get("prompts").copied(),
        oddities,
        ending,
        hello,
    })
}
