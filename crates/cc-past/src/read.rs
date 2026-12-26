//! From the files of Claude Code to [`crate::facts`]. It only reads, and what was said does not get out of here.
//!
//! - `lines`: a file line by line, with only one of them in memory.
//! - `json`: looks for a few things in a line and passes over the rest, without a copy.
//! - `names`: the few words that may get out.
//! - `agent`: from the lines of a file to what its agent did.

mod agent;
mod json;
mod lines;
mod names;

use crate::facts::{Agent, Session};
use crate::problem::Problem;
use lab_core::folder::{Folder, Kind};
use names::{About, Shared};
use std::collections::{BTreeSet, HashSet};
use std::ffi::{OsStr, OsString};
use std::hash::{BuildHasher, RandomState};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// The folder that has one for each project.
const PROJECTS: &str = "projects";
/// How the files of the agents begin, and those of all end.
const AGENT: &str = "agent-";
const LINES: &str = ".jsonl";

/// The folder of Claude Code on this computer: what `CLAUDE_CONFIG_DIR` says, or `.claude` in the home. A variable that
/// is empty says nothing.
pub fn usual(config: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let set = |variable: Option<OsString>| variable.filter(|text| !text.is_empty()).map(PathBuf::from);
    set(config).or_else(|| set(home).map(|home| home.join(".claude")))
}

/// The conversations that Claude Code has left in a folder. It is opened once, and no link inside of it is followed.
#[derive(Debug)]
pub struct Conversations {
    folder: Folder,
    /// Whether it is the folder of a single project, with the sessions.
    single: bool,
}

impl Conversations {
    /// Those of this folder: the one of Claude Code, that has `projects` inside, or `projects` itself, or the one of a
    /// single project, with its sessions.
    pub fn open(from: &Path) -> Result<Self, Problem> {
        let failed = |problem: std::io::Error| Problem::Folder(problem.kind());
        let folder = Folder::open(from).map_err(failed)?;
        if folder.kind(PROJECTS).map_err(failed)?.is_some() {
            // Whoever has them on another disk has a link here, and it is as much theirs as the path.
            let folder = Folder::open(from.join(PROJECTS)).map_err(failed)?;
            return Ok(Self { folder, single: false });
        }
        let is_session = |(name, _): &(OsString, Kind)| session_of(name).is_some();
        let single = folder.entries().map_err(failed)?.iter().any(is_session);
        Ok(Self { folder, single })
    }

    /// Where each session is, by the name of its folder and then by its id. Nothing of them has been read yet. What
    /// cannot be looked at is said next to them.
    pub fn places(&self) -> (Vec<Place>, Vec<Problem>) {
        let (mut places, mut problems) = (Vec::new(), Vec::new());
        let failed = |problem: std::io::Error| Problem::Project(problem.kind());
        if self.single {
            match sessions(&self.folder, None) {
                Ok(found) => places = found,
                Err(problem) => problems.push(failed(problem)),
            }
            return (places, problems);
        }
        let projects = self.folder.entries().unwrap_or_else(|problem| {
            problems.push(Problem::Folder(problem.kind()));
            Vec::new()
        });
        for (name, kind) in projects {
            // A link is asked for too, so that the system says why not. A file is not of a project.
            if !matches!(kind, Kind::Folder | Kind::Link) {
                continue;
            }
            match self.folder.enter(&name).and_then(|folder| sessions(&folder, Some(&name))) {
                Ok(found) => places.extend(found),
                Err(problem) => problems.push(failed(problem)),
            }
        }
        (places, problems)
    }

    /// What a session did, with all of its agents. It fails if the file of the main one cannot be read. What else could
    /// not be read is said next to it.
    pub fn read(&self, place: &Place) -> Result<(Session, Vec<Problem>), Problem> {
        let entered = place.project.as_ref().map(|name| self.folder.enter(name)).transpose();
        let mut shared = Shared::default();
        let main = entered.and_then(|entered| {
            let project = entered.as_ref().unwrap_or(&self.folder);
            let file = project.read(format!("{}{LINES}", place.session))?;
            let told = agent::read(file, true, &mut shared)?;
            Ok((told, others(project, place, &mut shared)))
        });
        let failed = |problem: std::io::Error| Problem::Session { session: place.session.clone(), why: problem.kind() };
        let (main, (others, broken, problems)) = main.map_err(failed)?;
        let mut agents = vec![main.agent];
        agents.extend(others);
        // Several files can have the same request, with its calls. They are of the first one.
        let (prints, mut asked, mut used) = (RandomState::new(), HashSet::new(), HashSet::new());
        for agent in &mut agents {
            agent.requests.retain(|request| asked.insert(prints.hash_one(&request.id)));
            agent.calls.retain(|call| used.insert(prints.hash_one(&call.id)));
        }
        let session = Session {
            id: place.session.clone(),
            project: main.folder.as_deref().and_then(names::project),
            agents,
            broken_lines: main.broken + broken,
            unread_files: problems.len() as i64,
        };
        Ok((session, problems))
    }
}

/// The sessions that are in the folder of a project.
fn sessions(folder: &Folder, project: Option<&OsStr>) -> std::io::Result<Vec<Place>> {
    let place = |session: &str| Place { project: project.map(OsStr::to_owned), session: session.to_owned() };
    let mut places: Vec<_> = folder.entries()?.iter().filter_map(|(name, _)| session_of(name).map(place)).collect();
    places.sort_by(|a, b| a.session.cmp(&b.session));
    Ok(places)
}

/// The id of the session that a file has. Other names are not of Claude Code, or are of an agent.
fn session_of(name: &OsStr) -> Option<&str> {
    let id = name.to_str()?.strip_suffix(LINES)?;
    (names::is_id(id) && !id.starts_with(AGENT)).then_some(id)
}

/// The agents that others launched in a session, in their order, how many of their lines are broken, and what could not
/// be read.
fn others(project: &Folder, place: &Place, shared: &mut Shared) -> (Vec<Agent>, i64, Vec<Problem>) {
    let (mut agents, mut broken, mut problems) = (Vec::new(), 0, Vec::new());
    let session = || place.session.clone();
    let folder = project.enter(&place.session).and_then(|folder| folder.enter("subagents"));
    let (folder, entries) = match folder.and_then(|folder| folder.entries().map(|entries| (folder, entries))) {
        Ok(found) => found,
        Err(problem) => {
            // Most sessions have none.
            if problem.kind() != ErrorKind::NotFound {
                problems.push(Problem::Agents { session: session(), why: problem.kind() });
            }
            return (agents, broken, problems);
        }
    };
    for (file, _) in &entries {
        let id = file.to_str().and_then(|name| name.strip_prefix(AGENT)?.strip_suffix(LINES));
        let Some(id) = id.filter(|id| names::is_id(id)) else { continue };
        let told = match folder.read(file).and_then(|file| agent::read(file, false, shared)) {
            Ok(told) => told,
            Err(problem) => {
                problems.push(Problem::Agent { session: session(), agent: id.to_owned(), why: problem.kind() });
                continue;
            }
        };
        broken += told.broken;
        let mut agent = Agent { id: Some(id.to_owned()), ..told.agent };
        let about = folder.read(format!("{AGENT}{id}.meta.json")).map_err(|problem| problem.kind());
        match about.and_then(About::read) {
            Ok(about) => {
                agent.name = about.name;
                agent.kind = about.kind;
                agent.parent = about.parent;
                agent.launched_by = about.launched_by;
                agent.effort = agent.effort.or(about.effort);
            }
            Err(ErrorKind::NotFound) => {}
            Err(why) => problems.push(Problem::Name { session: session(), agent: id.to_owned(), why }),
        }
        agents.push(agent);
    }
    // Those that did nothing are the last ones.
    let first = |agent: &Agent| agent.marks.first().map(|mark| mark.at);
    agents.sort_by(|a, b| (first(a).is_none(), first(a), a.called()).cmp(&(first(b).is_none(), first(b), b.called())));
    (agents, broken, problems)
}

/// Where a session is. Nobody but its owner needs to know, so it only says its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The name of the folder of its project. Nothing if that is the one that somebody said.
    project: Option<OsString>,
    session: String,
}

impl Place {
    /// The id of the session.
    pub fn session(&self) -> &str {
        &self.session
    }
}

/// The session that somebody means: the one that has this id, or the only one whose id begins like this. If it is in
/// several folders, the one of the first.
pub fn find<'a>(places: &'a [Place], said: &str) -> Result<&'a Place, Problem> {
    if let Some(place) = places.iter().find(|place| place.session == said) {
        return Ok(place);
    }
    let begin = || places.iter().filter(|place| !said.is_empty() && place.session.starts_with(said));
    let ids: BTreeSet<&str> = begin().map(Place::session).collect();
    if ids.len() > 1 {
        let ids = ids.into_iter().map(str::to_owned).collect();
        return Err(Problem::Several { said: said.to_owned(), ids });
    }
    begin().next().ok_or_else(|| Problem::Nobody(said.to_owned()))
}
