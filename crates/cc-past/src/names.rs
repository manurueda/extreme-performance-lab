//! Numbers in the place of names, to show an answer to somebody else (`--no-names`).
//!
//! What a project is called and what an agent was launched for can say what somebody works on. So can what somebody has
//! called a server of MCP, or an agent of their own. All of those get a number, before anybody works anything out with
//! them, so that no answer can forget it. What Claude Code brings keeps its name.

use crate::session::{MAIN, Session};
use std::collections::{BTreeMap, HashMap};

/// The agents that come with Claude Code. Another one gets a number, although it may come with it one day.
const KNOWN: [&str; 9] = [
    MAIN,
    "general-purpose",
    "claude",
    "claude-code-guide",
    "Explore",
    "fork",
    "Plan",
    "statusline-setup",
    "web-fetch",
];
/// How the name of a tool of a server of MCP begins: the name of the server comes behind.
const MCP: &str = "mcp__";

/// A number for each name. The same name has always the same one.
#[derive(Default)]
struct Numbers(HashMap<String, usize>);

impl Numbers {
    fn of(&mut self, what: &str, name: &str) -> String {
        let next = self.0.len() + 1;
        format!("{what} {}", self.0.entry(name.to_owned()).or_insert(next))
    }
}

/// Takes the names out of these sessions, that are in the order in which somebody will see them.
pub fn hide(sessions: &mut [Session]) {
    let (mut projects, mut kinds, mut tools) = (Numbers::default(), Numbers::default(), Numbers::default());
    for session in sessions {
        if let Some(name) = &mut session.project {
            *name = projects.of("project", name);
        }
        // The name of its file can have the one that somebody gave it. A number of its own is in hexadecimal.
        let plain = |id: &str| id == MAIN || id.bytes().all(|one| one.is_ascii_hexdigit());
        let ids = session.agents.iter().enumerate();
        let ids: HashMap<String, String> = ids
            .filter(|(_, agent)| !plain(&agent.id))
            .map(|(number, agent)| (agent.id.clone(), format!("agent {number}")))
            .collect();
        for (number, agent) in session.agents.iter_mut().enumerate().skip(1) {
            agent.name = Some(format!("agent {number}"));
            if let Some(hidden) = ids.get(&agent.id) {
                agent.id.clone_from(hidden);
            }
            if let Some(parent) = &mut agent.parent
                && !plain(parent)
            {
                *parent = ids.get(parent).cloned().unwrap_or_else(|| "another agent".to_owned());
            }
            if let Some(kind) = agent.kind.as_mut().filter(|kind| !KNOWN.contains(&kind.as_str())) {
                *kind = kinds.of("type", kind);
            }
        }
        for agent in &mut session.agents {
            let named = std::mem::take(&mut agent.track.tools).into_iter();
            let hidden = |(name, tool): (String, _)| {
                (if name.starts_with(MCP) { tools.of("tool of MCP", &name) } else { name }, tool)
            };
            agent.track.tools = named.map(hidden).collect::<BTreeMap<_, _>>();
        }
    }
}
