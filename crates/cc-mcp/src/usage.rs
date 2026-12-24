//! How often each tool of each server was used, from the events of the lab.

use anyhow::Result;
use lab_core::event::{Body, Event, Source};
use lab_core::{SessionId, ToolCallId};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

/// How often tools were used.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Usage {
    /// How many sessions there were.
    pub sessions: u64,
    /// Lines that nobody understood.
    pub broken: u64,
    /// By server and then by tool.
    pub servers: BTreeMap<String, BTreeMap<String, Uses>>,
}

/// How often one tool was used.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Uses {
    /// How many times.
    pub times: u64,
    /// How many of them are known to have failed.
    pub failed: u64,
    /// How large its answers were, all together, as far as somebody says it.
    pub answer_bytes: u64,
}

impl Usage {
    /// Reads files of events. What several sources saw of the same use counts once.
    pub fn read(files: &[PathBuf]) -> Result<Self> {
        let mut usage = Self::default();
        let mut sessions: HashSet<SessionId> = HashSet::new();
        let mut seen: HashMap<ToolCallId, (String, String)> = HashMap::new();
        let mut finished: HashSet<ToolCallId> = HashSet::new();
        // Of uses without a name, whoever saw most of them saw them all.
        let mut nameless: BTreeMap<(String, String), HashMap<Source, u64>> = BTreeMap::new();
        for file in files {
            let mut reader = lab_core::jsonl::Reader::<Event>::open(file)?;
            for event in reader.by_ref() {
                let event = event?;
                sessions.extend(event.session_id.clone());
                match event.body {
                    Body::ToolStarted { tool, mcp_server, .. } => {
                        let Some(which) = which(&tool, mcp_server.as_deref()) else { continue };
                        match event.tool_call_id {
                            Some(call) => {
                                if seen.insert(call, which.clone()).is_none() {
                                    usage.of(&which).times += 1;
                                }
                            }
                            None => *nameless.entry(which).or_default().entry(event.source).or_default() += 1,
                        }
                    }
                    Body::ToolFinished { tool, ok, output, .. } => {
                        let Some(call) = event.tool_call_id else { continue };
                        let Some(which) = which(&tool, None).or_else(|| seen.get(&call).cloned()) else { continue };
                        // A use whose beginning nobody saw is one too.
                        if seen.insert(call.clone(), which.clone()).is_none() {
                            usage.of(&which).times += 1;
                        }
                        if finished.insert(call) {
                            let uses = usage.of(&which);
                            uses.failed += u64::from(ok == Some(false));
                            uses.answer_bytes += output.map_or(0, |output| output.bytes);
                        }
                    }
                    _ => {}
                }
            }
            usage.broken += reader.broken();
        }
        for (which, sources) in nameless {
            usage.of(&which).times += sources.values().max().copied().unwrap_or_default();
        }
        usage.sessions = sessions.len() as u64;
        Ok(usage)
    }

    fn of(&mut self, (server, tool): &(String, String)) -> &mut Uses {
        self.servers.entry(server.clone()).or_default().entry(tool.clone()).or_default()
    }

    /// How often the tools of this server were used, by the name that it has in the settings.
    pub fn server(&self, name: &str) -> BTreeMap<String, Uses> {
        self.servers.get(&plain(name)).cloned().unwrap_or_default()
    }

    /// How often this tool was used.
    pub fn tool(&self, server: &str, tool: &str) -> Uses {
        self.server(server).get(&plain(tool)).copied().unwrap_or_default()
    }
}

/// Claude Code calls them `mcp__server__tool`, with a `_` for whatever is no letter, digit, `_` or `-`.
fn which(tool: &str, server: Option<&str>) -> Option<(String, String)> {
    let long = tool.strip_prefix("mcp__").and_then(|rest| match server {
        Some(server) => {
            rest.strip_prefix(&plain(server)).and_then(|rest| rest.strip_prefix("__")).map(|tool| (server, tool))
        }
        None => rest.split_once("__"),
    });
    let (server, tool) = long.or(server.map(|server| (server, tool)))?;
    Some((plain(server), plain(tool)))
}

fn plain(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::clock::{Clock, ManualClock};
    use lab_core::private::Sealed;

    #[test]
    fn each_use_counts_once() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("events.jsonl");
        let mut writer = lab_core::jsonl::Writer::open(&path).unwrap();
        let now = ManualClock::new().now();
        let mut write = |source, call: Option<&str>, body| {
            let mut event = Event::new(now, source, body);
            event.session_id = Some("s".into());
            event.tool_call_id = call.map(Into::into);
            writer.write(&event).unwrap();
        };
        let started = |tool: &str, server: Option<&str>| Body::ToolStarted {
            tool: tool.into(),
            mcp_server: server.map(Into::into),
            input: None,
        };
        let finished = |tool: &str, ok| Body::ToolFinished {
            tool: tool.into(),
            ok: Some(ok),
            duration_ms: None,
            output: Some(Sealed::size_only(10)),
        };
        write(Source::Cli, Some("1"), started("mcp__my_docs__search", None));
        write(Source::Hook, Some("1"), started("search", Some("my docs")));
        write(Source::Hook, Some("1"), finished("mcp__my_docs__search", false));
        write(Source::Cli, Some("1"), finished("mcp__my_docs__search", false));
        write(Source::Cli, Some("2"), started("Read", None));
        write(Source::Cli, Some("3"), finished("mcp__other__a", true));
        write(Source::Hook, None, started("mcp__other__b", None));
        write(Source::Otel, None, started("mcp__other__b", None));
        write(Source::Otel, None, started("mcp__other__b", None));
        let usage = Usage::read(&[path]).unwrap();
        assert_eq!(usage.tool("my docs", "search"), Uses { times: 1, failed: 1, answer_bytes: 10 });
        assert_eq!(usage.tool("other", "a").times, 1);
        assert_eq!(usage.tool("other", "b").times, 2);
        assert_eq!((usage.sessions, usage.servers.len()), (1, 2));
        assert!(usage.server("nobody").is_empty());
    }
}
