//! The answers for whoever may not know what the projects and the agents are called: a number in the place of each name.
//!
//! It is done in the answer, before anybody writes it. So the terminal, `--json` and the page have no name to hide. What
//! Claude Code itself brings stays as it is, and so does an id that is only an id. Everything else that comes from a file
//! goes, whatever it is: somebody chose it, and it may say whose the project is.

use crate::json::{By, Cost, Group, Listed, Shown};
use crate::model::{MAIN, Unread, Which};
use lab_core::say::UNKNOWN;
use std::collections::HashMap;

/// The types of agent that come with Claude Code.
const TYPES: [&str; 10] = [
    MAIN,
    "general-purpose",
    "Explore",
    "Plan",
    "claude",
    "claude-code-guide",
    "statusline-setup",
    "output-style-setup",
    "web-fetch",
    "fork",
];
/// How hard Claude Code can ask a model to think.
const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
/// What Bedrock puts before the name of a model of Anthropic: where it runs.
const REGIONS: [&str; 9] = ["", "us.", "us-gov.", "eu.", "apac.", "jp.", "au.", "ca.", "global."];

/// Which number each name has. That of a project goes by when its first session began, so that the filters do not change it.
/// The others go by when each one comes in the answer. All of them keep it.
#[derive(Debug, Clone, Default)]
pub struct Numbers {
    projects: Order,
    sessions: Order,
    /// `own type`, `MCP tool` and the like, and those that there are of each kind.
    own: HashMap<&'static str, Order>,
}

/// Names in the order in which they came.
#[derive(Debug, Clone, Default)]
struct Order(HashMap<String, usize>);

impl Order {
    /// The first name is number 1.
    fn number(&mut self, name: &str) -> usize {
        if let Some(number) = self.0.get(name) {
            return *number;
        }
        let number = self.0.len() + 1;
        self.0.insert(name.to_owned(), number);
        number
    }
}

impl Numbers {
    /// The first project is number 1. These are all that there are, as [`crate::read::Past::projects`] gives them. One that
    /// is not among them gets a new number when it comes, and keeps it: a name never gets out because nobody knew it.
    pub fn of(projects: Vec<String>) -> Self {
        let mut numbers = Self::default();
        for name in projects {
            numbers.projects.number(&name);
        }
        numbers
    }

    /// Takes the names out of what a list says of a session.
    pub fn listed(&mut self, one: &mut Listed) {
        self.session(&mut one.session);
        if !crate::broken(72) {
            self.project(&mut one.project);
        }
        if !crate::broken(79) {
            self.cost(&mut one.cost);
        }
        if !crate::broken(81) {
            self.unread(&mut one.unread);
        }
    }

    /// Takes the names out of a session from the inside. An agent is its number wherever it is: as whoever worked, as whoever
    /// launched another one, and in the path.
    pub fn shown(&mut self, one: &mut Shown) {
        self.listed(&mut one.whole);
        for round in &mut one.by_round {
            if !crate::broken(73) {
                self.cost(&mut round.cost);
            }
        }
        let mut agents: HashMap<String, usize> =
            one.by_agent.iter().map(|agent| (agent.agent.clone(), agent.number)).collect();
        let mut more = one.by_agent.iter().map(|agent| agent.number).max().unwrap_or(0);
        let mut agent_id = |id: &mut String| {
            if *id != MAIN && !only_an_id(id) {
                // Whoever launched one of them may have no file. It gets the next number.
                let number = *agents.entry(id.clone()).or_insert_with(|| {
                    more += 1;
                    more
                });
                // A number alone could be the id of another one.
                *id = format!("agent-{number}");
            }
        };
        for piece in &mut one.path {
            if !crate::broken(74) {
                agent_id(&mut piece.agent);
            }
        }
        for agent in &mut one.by_agent {
            agent_id(&mut agent.agent);
            if !crate::broken(75) {
                agent.parent.iter_mut().for_each(&mut agent_id);
            }
            agent.name = (agent.number > 0).then(|| agent.number.to_string());
            agent.kind.iter_mut().for_each(|kind| self.kind(kind));
            agent.effort.iter_mut().for_each(|effort| self.effort(effort));
            if !crate::broken(76) {
                agent.models.iter_mut().for_each(|model| self.model(model));
            }
            if !crate::broken(77) {
                self.cost(&mut agent.cost);
            }
        }
        for one in &mut one.by_tool {
            if !crate::broken(78) {
                self.tool(&mut one.tool);
            }
        }
    }

    /// Takes the names out of the groups of a cost, or out of all of it together.
    pub fn groups(&mut self, some: &mut [Group]) {
        for one in some {
            match one.by {
                By::Day => {}
                By::Project => self.project(&mut one.key),
                By::Model => one.key.iter_mut().for_each(|model| self.model(model)),
                By::Agent => one.key.iter_mut().for_each(|kind| self.kind(kind)),
            }
            if !crate::broken(80) {
                self.cost(&mut one.cost);
            }
            if !crate::broken(82) {
                self.unread(&mut one.unread);
            }
        }
    }

    /// Takes the names out of a cost: those of the models that somebody has for themselves.
    pub fn cost(&mut self, one: &mut Cost) {
        one.no_price.iter_mut().for_each(|model| self.model(model));
    }

    /// Takes the names out of the files that cannot be read. An agent whose id has a name in it is left without one.
    pub fn unread(&mut self, files: &mut [Unread]) {
        for file in files {
            self.session(&mut file.session);
            match &mut file.what {
                Which::Agent(id) | Which::NameOf(id) if !only_an_id(id) => id.clear(),
                _ => {}
            }
        }
    }

    fn project(&mut self, project: &mut Option<String>) {
        if let Some(name) = project {
            *name = self.projects.number(name).to_string();
        }
    }

    /// Claude Code calls them by a UUID, but anybody can copy a file and call it something. The number is short, because of
    /// an id only the first eight letters are said.
    fn session(&mut self, id: &mut String) {
        if !nobody_chose(id) {
            *id = format!("own-{}", self.sessions.number(id));
        }
    }

    fn kind(&mut self, kind: &mut String) {
        self.own("own type", TYPES.contains(&kind.as_str()), kind);
    }

    fn effort(&mut self, effort: &mut String) {
        self.own("own effort", EFFORTS.contains(&effort.as_str()), effort);
    }

    /// Those of Claude Code are words such as `Bash` or `ListMcpResourcesTool`, and no other one is.
    fn tool(&mut self, tool: &mut String) {
        let what = if tool.starts_with("mcp__") { "MCP tool" } else { "own tool" };
        let known = tool.starts_with(|first: char| first.is_ascii_uppercase())
            && tool.bytes().all(|letter| letter.is_ascii_alphabetic());
        self.own(what, known || *tool == UNKNOWN, tool);
    }

    /// Those of Anthropic have the name that everybody knows, also in other clouds.
    fn model(&mut self, model: &mut String) {
        let name = match model.split_once("anthropic.") {
            Some((region, name)) if REGIONS.contains(&region) => name,
            _ => model.as_str(),
        };
        let known = name.starts_with("claude-") || name == UNKNOWN;
        self.own("own model", known, model);
    }

    /// Puts a number in the place of a name, if it is not one that everybody knows.
    fn own(&mut self, what: &'static str, known: bool, name: &mut String) {
        if !known {
            *name = format!("{what} {}", self.own.entry(what).or_default().number(name));
        }
    }
}

/// Whether the id of a session is only a UUID, or the beginning of one, and not what somebody has called its file.
pub(crate) fn nobody_chose(id: &str) -> bool {
    id.split('-').all(only_an_id)
}

/// Whether these are only the figures that a computer made up. That of an agent that somebody gave a name to has it inside.
fn only_an_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|letter| letter.is_ascii_hexdigit())
}
