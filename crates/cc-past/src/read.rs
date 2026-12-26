//! From the files of Claude Code to [`crate::facts`]. It only reads, and what was said does not get out of here.
//!
//! - `lines`: a file line by line, with only one of them in memory.
//! - `json`: looks for a few things in a line and passes over the rest, without a copy.
//! - `names`: the few words that may get out.
//! - `agent`: from the lines of a file to what its agent did.
//! - `others`: the agents of a session apart from the main one, and where their files are.

mod agent;
mod json;
mod lines;
mod names;
mod others;

pub use names::composed;

use crate::facts::Session;
use crate::problem::{Problem, Why};
use agent::Whose;
use lab_core::folder::{Folder, Kind};
use names::Shared;
use others::Others;
use std::collections::{BTreeSet, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::hash::{BuildHasher, RandomState};
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};

/// The folder that has one for each project.
pub const PROJECTS: &str = "projects";
/// How the files of the agents begin, and those of all end.
const AGENT: &str = "agent-";
const LINES: &str = ".jsonl";
/// How large a file that is read all at once can be.
const LARGEST: u64 = 1 << 20;

/// The folder of Claude Code on this computer: what `CLAUDE_CONFIG_DIR` says, or `.claude` in the home. A variable that
/// is empty says nothing.
pub fn usual(config: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let set = |variable: Option<OsString>| variable.filter(|text| !text.is_empty()).map(PathBuf::from);
    set(config).or_else(|| set(home).map(|home| home.join(".claude")))
}

/// What a small file says, such as the one with the prices.
pub fn small(file: File) -> io::Result<String> {
    let mut bytes = Vec::new();
    file.take(LARGEST + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LARGEST {
        return Err(ErrorKind::FileTooLarge.into());
    }
    String::from_utf8(bytes).map_err(|_| ErrorKind::InvalidData.into())
}

/// The conversations that Claude Code has left in a folder. It is opened once, and no link inside of it is followed.
#[derive(Debug)]
pub struct Conversations(Folder);

impl Conversations {
    /// Those of this folder: the one of Claude Code, that has `projects` inside, or `projects` itself, or the one of a
    /// single project, with its sessions.
    pub fn open(from: &Path) -> Result<Self, Problem> {
        let open = || {
            let folder = Folder::open(from)?;
            // Whoever has them on another disk has a link here, and it is as much theirs as the path.
            if folder.kind(PROJECTS)?.is_some() { Folder::open(from.join(PROJECTS)) } else { Ok(folder) }
        };
        open().map(Self).map_err(|problem: io::Error| Problem::Folder(problem.kind()))
    }

    /// Where each session is, by the name of its folder and then by its id. Nothing of them has been read yet. What
    /// cannot be looked at is said next to them.
    pub fn places(&self) -> (Vec<Place>, Vec<Problem>) {
        let inside = match self.0.entries() {
            Ok(inside) => inside,
            Err(problem) => return (Vec::new(), vec![Problem::Folder(problem.kind())]),
        };
        // Those that are here come first: this can be the folder of a single project.
        let (mut places, mut problems) = (sessions(&inside, None), Vec::new());
        for (name, kind) in &inside {
            // A link is asked for too, so that the system says why not.
            if !matches!(kind, Kind::Folder | Kind::Link) || session_of(name).is_some() {
                continue;
            }
            match self.0.enter(name).and_then(|folder| folder.entries()) {
                Ok(inside) => places.extend(sessions(&inside, Some(name))),
                Err(problem) => problems.push(Problem::Project(why(&self.0, name, &problem))),
            }
        }
        (places, problems)
    }

    /// What a session did, with all of its agents. It fails if the file of the main one cannot be read. What else could
    /// not be read is said next to it.
    pub fn read(&self, place: &Place) -> Result<(Session, Vec<Problem>), Problem> {
        let failed = |why: Why| Problem::Session { session: place.session.clone(), why };
        let enter = |name| self.0.enter(name).map_err(|problem| failed(why(&self.0, name, &problem)));
        let entered = place.project.as_deref().map(enter).transpose()?;
        let project = entered.as_ref().unwrap_or(&self.0);
        let (file, mut shared) = (format!("{}{LINES}", place.session), Shared::default());
        let main = project.read(&file).and_then(|file| agent::read(file, Whose::Main, &mut shared));
        let main = main.map_err(|problem| failed(why(project, &file, &problem)))?;
        let Others { agents: others, broken, problems, .. } = Others::of(&place.session, project, &mut shared);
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

/// The sessions among what a folder has inside.
fn sessions(inside: &[(OsString, Kind)], project: Option<&OsStr>) -> Vec<Place> {
    let place = |session: &str| Place { project: project.map(OsStr::to_owned), session: session.to_owned() };
    let mut places: Vec<_> = inside.iter().filter_map(|(name, _)| session_of(name).map(place)).collect();
    places.sort_by(|a, b| a.session.cmp(&b.session));
    places
}

/// The id of the session that a file has. Other names are not of Claude Code, or are of an agent.
fn session_of(name: &OsStr) -> Option<&str> {
    let id = name.to_str()?.strip_suffix(LINES)?;
    (names::is_id(id) && !id.starts_with(AGENT)).then_some(id)
}

/// Why nobody can read what has this name. The system does not know that we follow no link.
fn why(folder: &Folder, name: impl AsRef<OsStr>, problem: &io::Error) -> Why {
    match folder.kind(name) {
        Ok(Some(Kind::Link)) => Why::Link,
        Ok(Some(Kind::Other)) => Why::Strange,
        Ok(Some(Kind::Folder)) if problem.kind() == ErrorKind::InvalidInput => Why::Strange,
        _ => Why::System(problem.kind()),
    }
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
