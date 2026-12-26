//! What there is in the folder: which names are those of a session, and which ones those of its agents. Here nobody looks
//! inside of a file.

use super::clean;
use crate::model::MAIN;
use crate::problem::reason;
use lab_core::folder::{Folder, Kind};
use lab_core::say::many;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsString;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

/// How a file with lines is called at the end.
const LINES: &str = ".jsonl";
/// How the file is called at the end that says who an agent is.
const ABOUT: &str = ".meta.json";
/// The folder of the agents, inside of that of their session.
const AGENTS: &str = "subagents";
/// How the file of an agent is called at the beginning.
const AGENT: &str = "agent-";
/// What the name of a file has in it when Claude Code set it aside and began another one.
const SET_ASIDE: &str = ".orphaned-";
/// How many folders one inside of the other can be among the agents of a session. A workflow has two.
const DEEPEST: usize = 8;

/// A session that is there, and that nobody has read yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Its id.
    pub id: String,
    /// In how many folders there is one with this id. Nearly always in one.
    pub folders: usize,
    /// From the folder of all of them, where its own folder is. Its file is beside, with `.jsonl` at the end.
    path: PathBuf,
}

/// The files with the lines of an agent. The paths begin in the folder of all the sessions.
#[derive(Debug, Default)]
pub(super) struct Files {
    /// [`MAIN`], or its id.
    pub id: String,
    /// Nearly always one. Of some agents of a workflow the end is in another folder.
    pub lines: Vec<PathBuf>,
    /// How large they are.
    pub bytes: u64,
}

impl Files {
    /// Takes one more.
    fn with(&mut self, all: &Folder, path: PathBuf) {
        // It only says what to begin with, so nobody minds if it changes.
        self.bytes += all.path().join(&path).symlink_metadata().map_or(0, |about| about.len());
        self.lines.push(path);
    }
}

impl Found {
    fn new(folder: &Path, name: &str) -> Self {
        Self { id: clean(name), folders: 1, path: folder.join(name) }
    }

    /// The files of the main agent.
    pub(super) fn main(&self, all: &Folder) -> Files {
        let mut path = self.path.clone().into_os_string();
        path.push(LINES);
        let mut files = Files { id: MAIN.to_owned(), ..Files::default() };
        files.with(all, path.into());
        files
    }

    /// Those of the others, and why some of their folders cannot be read.
    pub(super) fn agents(&self, all: &Folder) -> (Vec<Files>, Vec<ErrorKind>) {
        let (mut found, mut closed) = (BTreeMap::<String, Files>::new(), Vec::new());
        let mut folders = vec![(self.path.join(AGENTS), 0)];
        while let Some((path, deep)) = folders.pop() {
            let inside = all.towards(&path, None).and_then(|(folder, name)| folder.enter(name)?.entries());
            let names = match inside {
                Ok(names) => names,
                // Most sessions have no agents.
                Err(problem) if deep == 0 && problem.kind() == ErrorKind::NotFound => continue,
                Err(problem) => {
                    closed.push(problem.kind());
                    continue;
                }
            };
            for (name, kind) in names {
                let said = name.to_string_lossy().into_owned();
                if let Some(id) = said.strip_prefix(AGENT).and_then(|said| said.strip_suffix(LINES)) {
                    let id = match clean(id) {
                        // Nobody else is called as the main one.
                        id if id == MAIN && !crate::broken(52) => format!("{AGENT}{id}"),
                        id => id,
                    };
                    if !id.is_empty() && (!said.contains(SET_ASIDE) || crate::broken(49)) {
                        found.entry(id).or_default().with(all, path.join(&name));
                    }
                    continue;
                }
                match kind {
                    Kind::Folder if crate::broken(51) => {}
                    Kind::Folder if deep < DEEPEST => folders.push((path.join(&name), deep + 1)),
                    Kind::Folder => closed.push(ErrorKind::Unsupported),
                    // A link can lead to more of them. We do not go there, so nobody knows.
                    Kind::Link if !said.contains('.') && !crate::broken(50) => closed.push(ErrorKind::NotADirectory),
                    _ => {}
                }
            }
        }
        (found.into_iter().map(|(id, files)| Files { id, ..files }).collect(), closed)
    }
}

/// Where the file is that says who an agent is, by that of one with its lines.
pub(super) fn about(lines: &Path) -> Option<PathBuf> {
    let name = lines.file_name()?.as_encoded_bytes().strip_suffix(LINES.as_bytes())?;
    let mut name = String::from_utf8(name.to_vec()).ok()?;
    name.push_str(ABOUT);
    Some(lines.with_file_name(name))
}

/// Whether there are files with lines in a folder: that of a session has none, and that of a project does.
fn has_lines(folder: &Folder) -> bool {
    folder
        .entries()
        .is_ok_and(|names| names.iter().any(|(name, _)| name.as_encoded_bytes().ends_with(LINES.as_bytes())))
}

/// Whether something is written like the id of a session, or like the beginning of one.
pub(super) fn is_id(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|one| one.is_ascii_alphanumeric() || matches!(one, b'-' | b'_'))
}

/// The sessions of a folder by id, and what else there is to say of it. It can be the one with all the projects, or that of
/// a single one.
pub(super) fn sessions(all: &Folder) -> io::Result<(Vec<Found>, Vec<String>)> {
    let mut seen = Seen::default();
    for name in seen.folder(all, all, Path::new(""))? {
        if let Err(problem) = all.enter(&name).and_then(|folder| seen.folder(all, &folder, Path::new(&name))) {
            seen.miss(&problem);
        }
    }
    let notes = seen.notes();
    let mut found = seen.found;
    let mut folders: HashMap<String, usize> = HashMap::new();
    for one in &found {
        *folders.entry(one.id.clone()).or_default() += 1;
    }
    for one in &mut found {
        one.folders = folders[&one.id];
    }
    found.sort_by(|a, b| (&a.id, &a.path).cmp(&(&b.id, &b.path)));
    Ok((found, notes))
}

/// What there is in some folders.
#[derive(Default)]
struct Seen {
    found: Vec<Found>,
    /// Files that Claude Code set aside.
    old: usize,
    /// Links. We do not look where they go.
    links: usize,
    /// Files with lines whose name is not the one of a session.
    strange: usize,
    /// Folders that cannot be read, by what the system says.
    closed: BTreeMap<String, usize>,
}

impl Seen {
    /// Takes the sessions that are in a folder, and returns the folders that are of none of them. `path` is where it is in
    /// the one with all of them.
    fn folder(&mut self, all: &Folder, folder: &Folder, path: &Path) -> io::Result<Vec<OsString>> {
        let (mut own, mut others) = (HashSet::new(), Vec::new());
        for (name, kind) in folder.entries()? {
            let said = name.to_string_lossy().into_owned();
            match said.strip_suffix(LINES) {
                _ if kind == Kind::Link => self.links += 1,
                Some(id) if is_id(id) => {
                    self.found.push(Found::new(path, id));
                    own.insert(id.to_owned());
                }
                Some(id) if id.contains(SET_ASIDE) => self.old += 1,
                Some(_) => self.strange += 1,
                None if kind == Kind::Folder => others.push(name),
                None => {}
            }
        }
        others.retain(|name| {
            let Some(id) = name.to_str().filter(|name| is_id(name)) else { return true };
            if own.contains(id) {
                return false;
            }
            match folder.enter(name).and_then(|inside| Ok((inside.kind(AGENTS)?, inside))) {
                // The file of a session can be gone, and its agents still be there.
                Ok((Some(Kind::Folder), inside)) if !has_lines(&inside) || crate::broken(53) => {
                    let one = Found::new(path, id);
                    let (agents, closed) = one.agents(all);
                    if !agents.is_empty() || !closed.is_empty() {
                        if !crate::broken(54) {
                            self.found.push(one);
                        }
                    }
                }
                Ok(_) => return true,
                Err(problem) => self.miss(&problem),
            }
            false
        });
        Ok(others)
    }

    fn miss(&mut self, problem: &io::Error) {
        *self.closed.entry(reason(problem.kind())).or_default() += 1;
    }

    /// What is not in any answer. No names, for a name here is that of somebody's folder.
    fn notes(&self) -> Vec<String> {
        let one = |count: usize, one: &'static str, more: &'static str| if count == 1 { one } else { more };
        let mut notes = Vec::new();
        if self.old > 0 {
            let copies = if self.old == 1 { "1 old copy".to_owned() } else { format!("{} old copies", self.old) };
            notes.push(format!("{copies} that Claude Code set aside {} not counted", one(self.old, "is", "are")));
        }
        for (why, count) in &self.closed {
            notes.push(format!("{} cannot be read: {why}", many(*count, "folder")));
        }
        if self.links > 0 {
            notes.push(format!("{} {} not followed", many(self.links, "link"), one(self.links, "is", "are")));
        }
        if self.strange > 0 {
            let (is, are) = ("is not called as a session, and is", "are not called as a session, and are");
            notes.push(format!("{} {} not counted", many(self.strange, "file"), one(self.strange, is, are)));
        }
        notes
    }
}
