//! Which sessions there are, by the names of their files. Nobody opens one here.

use super::clean::is_id;
use super::why;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// A session, by its files.
#[derive(Debug, Clone)]
pub struct Found {
    pub id: String,
    /// The name of the folder of its project. It is a path, so it is only for comparing.
    pub folder: String,
    /// The file of the main agent. It can be gone while those of its subagents are still there.
    pub main: Option<PathBuf>,
    /// The files of its subagents, by id.
    pub agents: Vec<AgentFiles>,
    /// Its subagents are there, and nobody lets us see which ones.
    pub closed: bool,
}

/// The files of a subagent.
#[derive(Debug, Clone)]
pub struct AgentFiles {
    pub id: String,
    pub lines: PathBuf,
    pub meta: Option<PathBuf>,
}

/// All the sessions of a folder, by id, and what could not be seen.
pub fn look(folder: &Path) -> io::Result<(Vec<Found>, Vec<String>)> {
    let (mut all, mut remarks) = (Vec::new(), Vec::new());
    for (name, path) in names(folder)? {
        match project(&name, &path) {
            Ok(found) => all.extend(found),
            // A file next to the folders is nothing of ours.
            Err(problem) if problem.kind() == ErrorKind::NotADirectory => {}
            Err(problem) => remarks.push(format!("the folder of a project could not be read: {}", why(&problem))),
        }
    }
    all.sort_by(|one, other| (&one.id, &one.folder).cmp(&(&other.id, &other.folder)));
    Ok((all, remarks))
}

/// What is in a folder, in order. Whoever has a name that is not text is not ours.
fn names(folder: &Path) -> io::Result<BTreeMap<String, PathBuf>> {
    let mut all = BTreeMap::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if let Ok(name) = entry.file_name().into_string() {
            all.insert(name, entry.path());
        }
    }
    Ok(all)
}

/// The sessions of a project.
fn project(folder: &str, path: &Path) -> io::Result<Vec<Found>> {
    let mut all = BTreeMap::new();
    for (name, path) in names(path)? {
        let id = name.strip_suffix(".jsonl").unwrap_or(&name);
        if !is_id(id) {
            continue;
        }
        let one = all.entry(id.to_owned()).or_insert_with(|| Found {
            id: id.to_owned(),
            folder: folder.to_owned(),
            main: None,
            agents: Vec::new(),
            closed: false,
        });
        if id.len() < name.len() {
            one.main = Some(path);
            continue;
        }
        match agents(&path.join("subagents")) {
            Ok(agents) => one.agents = agents,
            // Nobody launched any, or this is something else.
            Err(problem) if matches!(problem.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {}
            Err(_) => one.closed = true,
        }
    }
    Ok(all.into_values().filter(|one| one.main.is_some() || !one.agents.is_empty() || one.closed).collect())
}

/// The subagents of a session.
fn agents(folder: &Path) -> io::Result<Vec<AgentFiles>> {
    let names = names(folder)?;
    let one = |(name, path): (&String, &PathBuf)| {
        let id = name.strip_prefix("agent-")?.strip_suffix(".jsonl").filter(|id| is_id(id))?;
        let meta = names.get(&format!("agent-{id}.meta.json")).cloned();
        Some(AgentFiles { id: id.to_owned(), lines: path.clone(), meta })
    };
    Ok(names.iter().filter_map(one).collect())
}

impl Found {
    /// When somebody wrote in it for the last time, if the system says it.
    pub fn written(&self) -> Option<SystemTime> {
        let files = self.main.iter().chain(self.agents.iter().map(|agent| &agent.lines));
        files.filter_map(|file| fs::metadata(file).ok()?.modified().ok()).max()
    }
}
