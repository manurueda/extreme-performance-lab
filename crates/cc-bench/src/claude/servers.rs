//! The MCP servers that a task brings.
//!
//! Claude Code finds them in the `.mcp.json` of the project only in some setups: with the settings of the project, without
//! `--strict-mcp-config`, and in a terminal only if a person approves them. So they are given by name, the same in every
//! arm, and a run where one of them was not there is not measured as if it had been.

use anyhow::{Context, Result, bail};
use lab_core::Event;
use lab_core::event::{Body, Source};
use lab_core::task::Task;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// What Claude Code gets, so that the servers of a task are there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Servers {
    /// How they are called.
    pub names: Vec<String>,
    /// The file that has them, and those of the arm.
    pub file: PathBuf,
}

impl Servers {
    /// Those of this task, whose copy is in `work`. If the arm has servers too, a file `next_to_it` has all of them, and
    /// of two with one name the one of the arm wins: that is how an arm tries another server for the same task.
    pub fn of(task: &Task, work: &Path, arm: Option<&Path>, next_to_it: &Path) -> Result<Option<Self>> {
        let Some(own) = &task.servers else { return Ok(None) };
        let own = work.join(own);
        let brought = read(&own)?;
        if brought.is_empty() {
            bail!("{} has no server in `mcpServers`", own.display());
        }
        let names = brought.keys().cloned().collect();
        let Some(arm) = arm else { return Ok(Some(Self { names, file: own })) };
        let mut all = brought;
        all.extend(read(arm)?);
        let file = next_to_it.join("servers.json");
        lab_core::jsonl::replace(&file, json!({ "mcpServers": all }).to_string().as_bytes())?;
        Ok(Some(Self { names, file }))
    }

    /// The rules that allow all of their tools. Whoever brings a server wants it to be used.
    pub fn rules(&self) -> impl Iterator<Item = String> + '_ {
        self.names.iter().map(|name| format!("mcp__{}__*", plain(name)))
    }
}

pub(crate) fn read(file: &Path) -> Result<Map<String, Value>> {
    let bytes = std::fs::read(file).with_context(|| format!("{} cannot be read", file.display()))?;
    let mut all: Value = serde_json::from_slice(&bytes).with_context(|| format!("{} is no JSON", file.display()))?;
    match all.get_mut("mcpServers").map(Value::take) {
        Some(Value::Object(servers)) => Ok(servers),
        _ => bail!("{} has no `mcpServers`", file.display()),
    }
}

/// As the name of a server is in the name of its tools.
pub(crate) fn plain(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect()
}

/// Which of these servers were not there, by what was seen of a run, and what is known of it.
pub(crate) fn missing(who: &str, names: &[String], events: &[Event]) -> Vec<String> {
    // The telemetry says how a connection went, and not of which server. In a terminal there is nothing else.
    let unnamed = events.iter().filter(|event| match &event.body {
        Body::McpConnection { server: None, status, transport: Some(transport), .. } => {
            event.source == Source::Otel
                && status == "connected"
                && ["stdio", "http", "sse", "ws"].contains(&transport.as_str())
        }
        _ => false,
    });
    let enough = unnamed.count() >= names.len();
    let look = |name: &String| {
        let said: BTreeSet<&str> = events
            .iter()
            .filter_map(|event| match &event.body {
                Body::McpConnection { server: Some(server), status, .. } if server == name => Some(status.as_str()),
                _ => None,
            })
            .collect();
        let tools = format!("mcp__{}__", plain(name));
        let used = events.iter().any(
            |event| matches!(&event.body, Body::ToolFinished { tool, ok: Some(true), .. } if tool.starts_with(&tools)),
        );
        // One that is still on its way when the session begins can come later.
        let how = match said.iter().find(|status| !["connected", "pending"].contains(status)) {
            Some(status) => format!("it was `{status}`"),
            None if said.contains("connected") || used || enough => return None,
            None if said.is_empty() => "nobody saw it connected".to_owned(),
            None => "it was still `pending`".to_owned(),
        };
        Some(format!("{who} the MCP server `{name}`, and {how}"))
    };
    names.iter().filter_map(look).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::clock::{Clock, ManualClock};

    fn task(servers: &str) -> Task {
        toml::from_str(&format!(
            "id = 'EP-90'\ntitle = 't'\nsize = 'small'\nsplit = 'development'\ntimeout_s = 1\n{servers}\n\
             [[start]]\nfrom = 'folder'\npath = 'start'\n[[check]]\nname = 'c'\ncommand = ['true']\n"
        ))
        .unwrap()
    }

    #[test]
    fn the_servers_of_a_task_and_of_an_arm_are_together() {
        let folder = tempfile::tempdir().unwrap();
        let at = |name: &str| folder.path().join(name);
        std::fs::write(at("own.json"), r#"{"mcpServers": {"my docs": {"command": "a"}, "b": {"command": "b"}}}"#)
            .unwrap();
        std::fs::write(at("arm.json"), r#"{"mcpServers": {"b": {"command": "faster"}, "c": {"command": "c"}}}"#)
            .unwrap();
        let of = |task: &Task, arm: Option<&Path>| Servers::of(task, folder.path(), arm, folder.path());
        assert_eq!(of(&task(""), None).unwrap(), None);
        let brings = task("servers = 'own.json'");
        let alone = of(&brings, None).unwrap().unwrap();
        assert_eq!((alone.names.clone(), &alone.file), (vec!["b".to_owned(), "my docs".to_owned()], &at("own.json")));
        assert_eq!(alone.rules().collect::<Vec<_>>(), ["mcp__b__*", "mcp__my_docs__*"]);

        let both = of(&brings, Some(&at("arm.json"))).unwrap().unwrap();
        assert_eq!(both.names, alone.names);
        let all = read(&both.file).unwrap();
        assert_eq!(all.keys().collect::<Vec<_>>(), ["b", "c", "my docs"]);
        assert_eq!(all["b"]["command"], "faster");

        for (name, text) in [("own.json", r#"{"mcpServers": {}}"#), ("own.json", "{}"), ("own.json", "{")] {
            std::fs::write(at(name), text).unwrap();
            assert!(of(&brings, None).is_err(), "{text}");
        }
        std::fs::remove_file(at("own.json")).unwrap();
        assert!(of(&brings, None).unwrap_err().to_string().contains("own.json"));
    }

    #[test]
    fn a_server_that_was_not_there_is_said() {
        let at = ManualClock::new().now();
        let said = |status: &str| {
            let (server, status) = (Some("my docs".to_owned()), status.to_owned());
            Event::new(at, Source::Cli, Body::McpConnection { server, status, transport: None, duration_ms: None })
        };
        let unnamed = |status: &str| {
            let (status, transport) = (status.to_owned(), Some("stdio".to_owned()));
            Event::new(at, Source::Otel, Body::McpConnection { server: None, status, transport, duration_ms: None })
        };
        let used = |ok| {
            let tool = "mcp__my_docs__search".to_owned();
            Event::new(
                at,
                Source::Cli,
                Body::ToolFinished { tool, ok: Some(ok), duration_ms: None, output: None, exit_code: None },
            )
        };
        let look = |events: &[Event]| missing("the task brings", &["my docs".to_owned()], events);
        for good in [
            vec![said("connected")],
            vec![said("pending"), used(true)],
            vec![said("pending"), unnamed("connected")],
            vec![unnamed("connected")],
        ] {
            assert_eq!(look(&good), Vec::<String>::new(), "{good:?}");
        }
        for (bad, why) in [
            (vec![], "nobody saw it"),
            (vec![unnamed("failed")], "nobody saw it"),
            (vec![said("pending"), used(false)], "`pending`"),
            // One that goes on in another process has to have it there too.
            (vec![said("connected"), said("failed")], "`failed`"),
        ] {
            let all = look(&bad);
            assert!(all.len() == 1 && all[0].contains(why), "{all:?}");
        }
        assert_eq!(missing("the task brings", &[], &[]), Vec::<String>::new());
    }
}
