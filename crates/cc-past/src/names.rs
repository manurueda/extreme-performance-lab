//! The answers for whoever may not know what the projects and the agents are called: a number in the place of each name.
//!
//! It is done in the answer, before anybody writes it. So the terminal, `--json` and the page have no name to hide.

use crate::json::{By, Group, Listed, Shown};

/// Which number each project has. It goes by when its first session began, so that the filters do not change it.
#[derive(Debug, Clone, Default)]
pub struct Numbers {
    projects: Vec<String>,
}

impl Numbers {
    /// The first project is number 1. These are all that there are, as [`crate::read::Past::projects`] gives them. One that
    /// is not among them gets a new number when it comes, and keeps it: a name never gets out because nobody knew it.
    pub fn of(projects: Vec<String>) -> Self {
        Self { projects }
    }

    /// Takes the names out of what a list says of a session.
    pub fn listed(&mut self, one: &mut Listed) {
        one.project = one.project.take().map(|name| self.project(name));
    }

    /// Takes the names out of a session from the inside: of the project, of the agents, and of the types and the tools that
    /// Claude Code does not bring.
    pub fn shown(&mut self, one: &mut Shown) {
        self.listed(&mut one.whole);
        for agent in &mut one.by_agent {
            agent.name = (agent.number > 0).then(|| agent.number.to_string());
            agent.kind = None;
        }
        one.by_tool.clear();
    }

    /// Takes the names out of the groups of a cost.
    pub fn groups(&mut self, some: &mut [Group]) {
        for one in some {
            one.key = match one.by {
                By::Day | By::Model => continue,
                By::Project => one.key.take().map(|name| self.project(name)),
                By::Agent => None,
            };
        }
    }

    fn project(&mut self, name: String) -> String {
        let at = self.projects.iter().position(|one| *one == name).unwrap_or_else(|| {
            self.projects.push(name);
            self.projects.len() - 1
        });
        (at + 1).to_string()
    }
}
