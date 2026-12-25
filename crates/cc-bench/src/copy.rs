//! A fresh copy of the beginning of a task, for one run.
//!
//! It is outside of any other repository, so that nothing of whoever measures is above it, and it is a repository of its
//! own with one commit and no remote. The same task always gives the same commit. If the task begins in several folders
//! and none of them is the working directory itself, each one is a repository.

use crate::files::{self, Scratch, fingerprint, inside};
use crate::git::{self, Kept};
use crate::program::{self, MOST_OUTPUT};
use crate::stop::Stop;
use anyhow::{Context, Result, bail};
use lab_core::private::names_a_secret;
use lab_core::task::{Start, Task};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// Files of a folder above that Claude Code reads too.
const READ_FROM_ABOVE: [&str; 5] = [".git", "CLAUDE.md", "CLAUDE.local.md", ".claude", ".mcp.json"];

/// Where copies are made.
#[derive(Debug, Clone)]
pub struct Places {
    base: PathBuf,
    kept: Kept,
    list: Option<PathBuf>,
}

impl Places {
    /// Copies go into `base`, or where the system has what is temporary, and what comes from the network stays in `kept`.
    /// It is an error if somebody above would have a say in the copies.
    pub fn new(base: Option<&Path>, kept: impl Into<PathBuf>) -> Result<Self> {
        let base = base.map_or_else(std::env::temp_dir, Path::to_owned);
        fs::create_dir_all(&base).with_context(|| format!("{} cannot be made", base.display()))?;
        let base = base.canonicalize()?;
        for folder in base.ancestors() {
            // The configuration of the user is not above the copy: it is what the settings of an arm are about.
            let above = |name: &&&str| **name != ".claude" || Some(folder) != home().as_deref();
            if let Some(name) = READ_FROM_ABOVE.iter().filter(above).find(|name| folder.join(name).exists()) {
                bail!(
                    "copies cannot be in {}, because {} has a say in them: choose another folder with --work",
                    base.display(),
                    folder.join(name).display()
                );
            }
        }
        Ok(Self { base, kept: Kept::new(kept), list: None })
    }

    /// Writes every folder that is made in this list too, so that whoever comes later can take away those of a program
    /// that was killed.
    pub fn listed(self, list: impl Into<PathBuf>) -> Self {
        Self { list: Some(list.into()), ..self }
    }

    /// A folder of ours that goes away with its owner.
    pub fn scratch(&self) -> Result<Scratch> {
        self.scratch_in(&self.base)
    }

    /// The same with a short path, because the one of a socket cannot be long.
    pub fn short_scratch(&self) -> Result<Scratch> {
        let scratch = self.scratch_in(Path::new("/tmp"))?;
        fs::set_permissions(scratch.path(), PermissionsExt::from_mode(0o700))?;
        Ok(scratch)
    }

    fn scratch_in(&self, base: &Path) -> Result<Scratch> {
        let scratch = Scratch::new(base)?;
        if let Some(list) = &self.list {
            lab_core::jsonl::Writer::open(list)?.write(&scratch.path())?;
        }
        Ok(scratch)
    }
}

fn home() -> Option<PathBuf> {
    PathBuf::from(std::env::var_os("HOME")?).canonicalize().ok()
}

/// A copy of the beginning of a task. It goes away with this.
#[derive(Debug)]
pub struct Copy {
    scratch: Scratch,
    /// The working directory.
    pub work: PathBuf,
    /// The repositories in it, by their folder, and the commit where each of them begins.
    pub repositories: BTreeMap<PathBuf, String>,
    /// What was, before anybody worked, in the places where hidden files go: the SHA-256 of each file, or nothing.
    pub before: BTreeMap<PathBuf, Option<String>>,
}

/// How the preparation went.
#[derive(Debug)]
pub enum Prepared {
    /// There is a copy.
    Ready(Copy),
    /// A step of the setup did not work, and this is what it said.
    Failed(String),
}

impl Copy {
    /// Makes the copy, puts the `more` files into it, and runs the setup of the task. What the setup writes goes to
    /// `log`.
    pub fn prepare(
        task: &Task,
        more: &BTreeMap<String, PathBuf>,
        env: &BTreeMap<String, String>,
        places: &Places,
        log: &Path,
        stop: &Stop,
    ) -> Result<Prepared> {
        let scratch = places.scratch()?;
        let work = scratch.path().join("work");
        fs::create_dir(&work)?;
        // First the one that is the working directory, if there is one, and then what goes inside.
        let mut starts: Vec<&Start> = task.start.iter().collect();
        starts.sort_by_key(|start| start.to().components().count());
        for start in &starts {
            let to = work.join(start.to());
            match start {
                Start::Folder { path, .. } => files::copy(&task.folder.join(path), &to, true)?,
                Start::Git { url, commit, .. } => places.kept.files(url, commit, &to, stop)?,
            }
        }
        for (name, file) in more {
            let bytes = fs::read(file).with_context(|| format!("{} cannot be read", file.display()))?;
            let mode = fs::metadata(file)?.permissions().mode();
            files::put(&work, Path::new(name), &bytes, mode)?;
        }

        let mut repositories = BTreeMap::new();
        for start in &starts {
            // What is inside of the working directory is part of it, if that is a repository.
            if !repositories.contains_key(Path::new("")) {
                repositories.insert(start.to().to_owned(), git::begin(&work.join(start.to()), stop)?);
            }
        }
        for step in &task.setup {
            let command = command(&step.command, &work, &step.in_folder, env);
            let limit = Duration::from_secs_f64(step.timeout_s);
            let said = open_log(log)?;
            let how = match program::run(command, said.try_clone()?, said, limit, stop) {
                Ok(ended) if ended.how.ok() => continue,
                Ok(ended) => ended.how.to_string(),
                Err(problem) => format!("cannot be started: {problem}"),
            };
            return Ok(Prepared::Failed(format!("`{}` of the setup {how}", step.command.join(" "))));
        }
        let mut before = BTreeMap::new();
        for path in hidden_files(task)?.into_keys() {
            let was = fingerprint(&work.join(&path));
            before.insert(path, was);
        }
        Ok(Prepared::Ready(Self { scratch, work, repositories, before }))
    }

    /// A place next to the working directory, that goes away with the copy.
    pub fn next_to_it(&self, name: &str) -> PathBuf {
        self.scratch.path().join(name)
    }

    /// Leaves it there when this goes, for somebody to look at it.
    pub fn keep(&mut self) {
        self.scratch.keep();
    }
}

/// The hidden files of all the checks of a task: where each one goes, and where it is.
pub fn hidden_files(task: &Task) -> Result<BTreeMap<PathBuf, Vec<PathBuf>>> {
    let mut all: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    for hidden in task.checks.iter().filter_map(|check| check.hidden.as_deref()) {
        for path in files_in(&task.folder.join(hidden))? {
            let from = task.folder.join(hidden).join(&path);
            let of = all.entry(path).or_default();
            if !of.contains(&from) {
                of.push(from);
            }
        }
    }
    Ok(all)
}

/// The files in a folder of hidden files. Only files: nobody hides a link.
pub(crate) fn files_in(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in files::walk(folder)? {
        let name = entry.path.file_name().unwrap_or_default();
        if entry.is.is_dir() || name == ".DS_Store" {
            continue;
        }
        if !entry.is.is_file() {
            bail!("{} is not a file, and only files can be hidden", folder.join(&entry.path).display());
        }
        found.push(entry.path);
    }
    Ok(found)
}

/// Adds to the end of a log, that only its owner can read.
pub(crate) fn open_log(path: &Path) -> Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut how = fs::OpenOptions::new();
    let file = how.create(true).append(true).mode(0o600).open(path);
    let file = file.with_context(|| format!("{} cannot be written", path.display()))?;
    if file.metadata()?.len() > MOST_OUTPUT {
        bail!("{} is too large to go on", path.display());
    }
    Ok(file)
}

/// A program of a task: its setup or one of its checks. It gets our environment without what looks like a secret,
/// because it can run what a model wrote, and without what whoever started us said to us and not to it.
pub(crate) fn command(words: &[String], work: &Path, folder: &Path, env: &BTreeMap<String, String>) -> Command {
    let mut command = Command::new(words.first().map_or("", String::as_str));
    command.args(words.get(1..).unwrap_or_default()).current_dir(work.join(folder));
    for (name, _) in std::env::vars_os() {
        let text = name.to_string_lossy();
        if names_a_secret(&text) || is_ours(&text) || is_for_claude(&text) {
            command.env_remove(&name);
        }
    }
    // Who looks for a repository does not go out of the copy.
    command.env("GIT_CEILING_DIRECTORIES", work.parent().unwrap_or(work));
    command.envs(env.iter().filter(|(name, _)| !is_for_claude(name)));
    command
}

/// What Cargo, Git, the tests and our own programs say to who runs inside of them. For whoever we start it would be a lie.
pub(crate) fn is_ours(name: &str) -> bool {
    const NAMES: [&str; 13] = [
        lab_core::lab::VARIABLE,
        cc_profiler::setup::EVENTS,
        cc_profiler::setup::RUN,
        cc_profiler::setup::KEY,
        "CC_CACHE_DIR",
        "CARGO",
        "CARGO_TARGET_DIR",
        "CARGO_BUILD_TARGET_DIR",
        "CARGO_MAKEFLAGS",
        "RUSTUP_TOOLCHAIN",
        "RUST_RECURSION_COUNT",
        "MAKEFLAGS",
        "OLDPWD",
    ];
    let begins = [
        "CARGO_PKG_",
        "CARGO_MANIFEST_",
        "CARGO_BIN_",
        "CARGO_CRATE_",
        "CARGO_PRIMARY_",
        "NEXTEST",
        "GIT_",
        "CC_RESOURCES_",
    ];
    NAMES.contains(&name) || begins.iter().any(|begin| name.starts_with(begin))
}

/// What is for Claude Code and for nobody else.
pub(crate) fn is_for_claude(name: &str) -> bool {
    name == "CLAUDECODE" || ["CLAUDE_", "ANTHROPIC_"].iter().any(|begin| name.starts_with(begin))
}

/// Whether a file of an arm goes into the copy, and not somewhere else.
pub fn stays(name: &str) -> bool {
    !name.is_empty() && inside(Path::new(name))
}
