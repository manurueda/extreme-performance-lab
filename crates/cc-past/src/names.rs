//! Numbers in place of names, for `--no-names`: what is left can be shown to anybody.

use crate::answer::{By, Comparison, Cost, Show, Summary};
use std::collections::HashMap;

/// The types of agents that Claude Code brings, and that of the main one. They say nothing of whoever uses them.
const TYPES: [&str; 8] =
    ["general-purpose", "Explore", "Plan", "statusline-setup", "claude-code-guide", "claude", "fork", "main"];

/// Gives a number to each name, in the order in which they come. The same name has the same number for as long as this
/// is there, so it is one for each answer.
#[derive(Debug, Default)]
pub struct Numbers {
    projects: HashMap<String, usize>,
    agents: HashMap<String, usize>,
    types: HashMap<String, usize>,
    tools: HashMap<String, usize>,
}

/// Puts a number where the name was.
fn number(names: &mut HashMap<String, usize>, what: &str, name: &mut String) {
    let next = names.len() + 1;
    let number = *names.entry(std::mem::take(name)).or_insert(next);
    *name = format!("{what} {number}");
}

impl Numbers {
    /// The projects of a list.
    pub fn list(&mut self, all: &mut [Summary]) {
        all.iter_mut().for_each(|one| self.project(&mut one.project));
    }

    /// The project of a session, what its agents are for, their types if somebody wrote them, and the tools of servers.
    pub fn show(&mut self, one: &mut Show) {
        self.project(&mut one.summary.project);
        for agent in &mut one.by_agent {
            if let Some(name) = &mut agent.name {
                number(&mut self.agents, "agent", name);
            }
            self.kind(&mut agent.kind);
        }
        for tool in one.by_tool.iter_mut().filter(|tool| tool.tool.starts_with("mcp__")) {
            number(&mut self.tools, "mcp tool", &mut tool.tool);
        }
    }

    /// The names of the groups, if they are of projects or of types of agents.
    pub fn cost(&mut self, all: &mut [Cost]) {
        for one in all {
            match one.by {
                By::Project => self.project(&mut one.key),
                By::Agent => self.kind(&mut one.key),
                By::Day | By::Model => {}
            }
        }
    }

    /// The projects of both sessions.
    pub fn compare(&mut self, both: &mut Comparison) {
        self.project(&mut both.a.project);
        self.project(&mut both.b.project);
    }

    fn project(&mut self, name: &mut Option<String>) {
        if let Some(name) = name {
            number(&mut self.projects, "project", name);
        }
    }

    fn kind(&mut self, name: &mut Option<String>) {
        if let Some(name) = name.as_mut().filter(|name| !TYPES.contains(&name.as_str())) {
            number(&mut self.types, "type", name);
        }
    }
}
