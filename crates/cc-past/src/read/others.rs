//! The agents of a session apart from the main one: where their files are, and what each one says.

use super::agent::{self, Whose};
use super::names::{self, About, Shared};
use super::{AGENT, LINES, why};
use crate::facts::{Agent, MAIN};
use crate::problem::{Problem, Why};
use lab_core::folder::{DEEPEST, Folder, Kind};
use std::collections::HashSet;
use std::ffi::OsStr;
use std::io::ErrorKind;

/// How the files that say what the agents are called end.
const ABOUT: &str = ".meta.json";

/// All of them.
pub struct Others<'a> {
    session: &'a str,
    shared: &'a mut Shared,
    /// Who has been read already. Whoever goes on with a workflow can copy its agents to another folder.
    known: HashSet<String>,
    /// By the time of their first mark, and then by their id. Those that did nothing are the last ones.
    pub agents: Vec<Agent>,
    /// How many of their lines are broken.
    pub broken: i64,
    /// What could not be read.
    pub problems: Vec<Problem>,
}

impl<'a> Others<'a> {
    /// Reads those of a session of this project.
    pub fn of(session: &'a str, project: &Folder, shared: &'a mut Shared) -> Self {
        let (known, agents, problems) = (HashSet::new(), Vec::new(), Vec::new());
        let mut others = Self { session, shared, known, agents, broken: 0, problems };
        let folder = others.enter(project, session.as_ref());
        if let Some(folder) = folder.and_then(|folder| others.enter(&folder, "subagents".as_ref())) {
            others.look(&folder, DEEPEST);
        }
        let first = |agent: &Agent| agent.marks.first().map(|mark| mark.at);
        others.agents.sort_by(|a, b| {
            (first(a).is_none(), first(a), a.called()).cmp(&(first(b).is_none(), first(b), b.called()))
        });
        others
    }

    /// Goes into a folder. Most sessions have none for agents, and that is no problem.
    fn enter(&mut self, above: &Folder, name: &OsStr) -> Option<Folder> {
        let entered = above.enter(name);
        if let Err(problem) = &entered
            && problem.kind() != ErrorKind::NotFound
        {
            self.unseen(why(above, name, problem));
        }
        entered.ok()
    }

    fn unseen(&mut self, why: Why) {
        self.problems.push(Problem::Agents { session: self.session.to_owned(), why });
    }

    /// Reads those of this folder, and those of the folders inside of it: each workflow has one for its agents.
    fn look(&mut self, folder: &Folder, deeper: usize) {
        let inside = match folder.entries() {
            Ok(inside) => inside,
            Err(problem) => return self.unseen(Why::System(problem.kind())),
        };
        for (name, kind) in inside {
            let text = name.to_string_lossy();
            if let Some(id) = text.strip_prefix(AGENT).and_then(|text| text.strip_suffix(LINES)) {
                self.read(folder, id);
                continue;
            }
            // Nobody knows where a link goes, so it is asked for too, and somebody hears that it is one. If it has what
            // an agent is called, they hear it with that agent.
            let more = kind == Kind::Folder || (kind == Kind::Link && !text.ends_with(ABOUT));
            if more && let Some(inside) = self.enter(folder, &name) {
                match deeper.checked_sub(1) {
                    Some(deeper) => self.look(&inside, deeper),
                    None => self.unseen(Why::Deep),
                }
            }
        }
    }

    /// Reads the files of an agent. Without the one with its name, it is there all the same.
    fn read(&mut self, folder: &Folder, id: &str) {
        // In every answer, only the main one is called like the main one.
        if !names::is_id(id) || id == MAIN {
            self.problems.push(Problem::Stranger(self.session.to_owned()));
            return;
        }
        if self.known.contains(id) {
            return;
        }
        let (session, agent) = (self.session.to_owned(), id.to_owned());
        let (about, lines) = (format!("{AGENT}{id}{ABOUT}"), format!("{AGENT}{id}{LINES}"));
        let about = match folder.read(&about).and_then(About::read) {
            Ok(about) => about,
            Err(problem) => {
                if problem.kind() != ErrorKind::NotFound {
                    let why = why(folder, &about, &problem);
                    self.problems.push(Problem::Name { session: session.clone(), agent: agent.clone(), why });
                }
                About::default()
            }
        };
        let whose = Whose::Other { launched_by: about.launched_by.as_deref() };
        let told = match folder.read(&lines).and_then(|file| agent::read(file, whose, self.shared)) {
            Ok(told) => told,
            Err(problem) => {
                let why = why(folder, &lines, &problem);
                self.problems.push(Problem::Agent { session, agent, why });
                return;
            }
        };
        self.known.insert(agent.clone());
        self.broken += told.broken;
        self.agents.push(Agent {
            id: Some(agent),
            name: about.name,
            kind: about.kind,
            parent: about.parent,
            effort: told.agent.effort.or(about.effort),
            launched_by: about.launched_by,
            ..told.agent
        });
    }
}
