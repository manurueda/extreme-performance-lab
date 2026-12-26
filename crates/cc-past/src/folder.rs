//! Where the sessions are.
//!
//! ```text
//! projects/
//!   -home-ana-shop/                       a folder for each place where somebody works
//!     5f3c….jsonl                         a session: the main agent
//!     5f3c…/subagents/agent-a1.jsonl      one of its subagents
//!     5f3c…/subagents/agent-a1.meta.json  what that one is called
//! ```
//!
//! It only looks. The names of these folders have paths of somebody in them, so no problem says where it was.

use anyhow::{Context, Result, anyhow, bail};
use lab_core::say::many;
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// How deep the files of the subagents of a session can be in their folder.
const DEEPEST: usize = 4;

/// The folder of Claude Code of whoever uses this computer.
pub fn home() -> Option<PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    set("CLAUDE_CONFIG_DIR").or_else(|| Some(set("HOME")?.join(".claude")))
}

/// Where Claude Code leaves the sessions of whoever uses this computer.
pub fn usual() -> Result<PathBuf> {
    let home = home().context("nobody says where your home is: say with --from where the sessions are")?;
    Ok(home.join("projects"))
}

/// Where a session is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Its name.
    pub session: String,
    /// What Claude Code calls the folder where it began.
    pub(crate) project: String,
    /// The file of the main agent. Nothing if only those of its subagents are left.
    pub(crate) main: Option<PathBuf>,
    /// The folder with the rest, that may not be there.
    pub(crate) beside: PathBuf,
}

impl Found {
    /// When somebody last wrote in it.
    pub(crate) fn changed(&self) -> Option<SystemTime> {
        self.main.as_ref()?.metadata().ok()?.modified().ok()
    }

    /// The files of its subagents, by their names. The second list is what could not be looked at.
    pub(crate) fn agents(&self) -> (Vec<(String, PathBuf)>, Vec<io::Error>) {
        let (mut found, mut problems) = (Vec::new(), Vec::new());
        let mut left = vec![(self.beside.join("subagents"), 0)];
        while let Some((folder, depth)) = left.pop() {
            let entries = match look(&folder) {
                Ok(entries) => entries,
                Err(problem) if problem.kind() == io::ErrorKind::NotFound => continue,
                Err(problem) => {
                    problems.push(problem);
                    continue;
                }
            };
            for path in entries {
                let name = name(&path);
                let agent = name.strip_prefix("agent-").and_then(|name| name.strip_suffix(".jsonl"));
                if let Some(agent) = agent {
                    found.push((agent.to_owned(), path));
                } else if depth < DEEPEST && path.is_dir() {
                    left.push((path, depth + 1));
                }
            }
        }
        found.sort();
        (found, problems)
    }
}

/// All the sessions in a folder: the one with the projects, the one of Claude Code above it, or that of one project. The
/// second list is what could not be looked at.
pub fn find(from: &Path) -> Result<(Vec<Found>, Vec<String>)> {
    // Its own name can say of which project it is, however somebody has said it.
    let from = &from.canonicalize().unwrap_or_else(|_| from.to_owned());
    let inside = from.join("projects");
    let from = if inside.is_dir() { &inside } else { from };
    let entries = match look(from) {
        Ok(entries) => entries,
        Err(problem) if problem.kind() == io::ErrorKind::NotFound => {
            bail!("there is no folder with sessions of Claude Code there: say with --from where they are")
        }
        Err(problem) => {
            return Err(anyhow!("{}", problem.kind())).context("the folder with the sessions cannot be read");
        }
    };
    let mut problems = Vec::new();
    // It can be the folder of one project itself, and then the folders in it are of its sessions.
    let mut all = sessions(from, &entries);
    let mut old = agents_beside(&entries);
    let beside: Vec<PathBuf> = all.iter().map(|one| one.beside.clone()).collect();
    for folder in entries.iter().filter(|path| path.is_dir() && !beside.contains(path)) {
        match look(folder) {
            Ok(entries) => {
                all.extend(sessions(folder, &entries));
                old += agents_beside(&entries);
            }
            Err(problem) => problems.push(format!("the folder of a project cannot be read: {}", problem.kind())),
        }
    }
    if old > 0 {
        let files = many(old, "file");
        problems.push(format!("nobody reads the agents of an older version ({files}), so what they cost is not here"));
    }
    Ok((all, problems))
}

/// How many files of agents are next to the sessions. Before each session had a folder for them, all were there, and
/// nothing in their names says of which session they are.
fn agents_beside(entries: &[PathBuf]) -> usize {
    entries.iter().map(|path| name(path)).filter(|name| name.starts_with("agent-") && name.ends_with(".jsonl")).count()
}

/// The sessions of a project, from what there is in its folder.
fn sessions(folder: &Path, entries: &[PathBuf]) -> Vec<Found> {
    let project = name(folder);
    let mut all = Vec::new();
    for path in entries {
        let name = name(path);
        if let Some(session) = name.strip_suffix(".jsonl").filter(|name| !name.starts_with("agent-")) {
            let (main, beside) = (Some(path.clone()), folder.join(session));
            all.push(Found { session: session.to_owned(), project: project.clone(), main, beside });
        } else if path.join("subagents").is_dir() && !folder.join(format!("{name}.jsonl")).exists() {
            all.push(Found { session: name, project: project.clone(), main: None, beside: path.clone() });
        }
    }
    all
}

/// What there is in a folder, by name.
fn look(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut all = std::fs::read_dir(folder)?.map(|entry| Ok(entry?.path())).collect::<io::Result<Vec<_>>>()?;
    all.sort();
    Ok(all)
}

fn name(path: &Path) -> String {
    path.file_name().unwrap_or(OsStr::new("")).to_string_lossy().into_owned()
}

/// What Claude Code calls the folder of the sessions that begin in this one.
pub(crate) fn called(folder: &str) -> String {
    folder.chars().map(|one| if one.is_ascii_alphanumeric() { one } else { '-' }).collect()
}
