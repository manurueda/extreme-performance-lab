//! Where Claude Code looks for its things, and how we read them: only regular files, never more than a limit, and with a
//! note of every one that was read, so that an inventory can be verified later.

use crate::clean;
use anyhow::{Context, bail};
use lab_core::private::Sealer;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// A file with instructions that is larger than this is skipped by Claude Code, and by us.
pub(crate) const MOST: u64 = 4 << 20;
/// `~/.claude.json` keeps a lot about every project.
const MOST_JSON: u64 = 64 << 20;
/// How many entries of the folders of a project we look at.
const MOST_ENTRIES: usize = 100_000;
/// How deep.
const DEEPEST: usize = 16;
/// Folders where nobody writes instructions, and where there are too many files.
const SKIPPED: [&str; 7] = [".git", "node_modules", "target", ".venv", "__pycache__", "worktrees", "DerivedData"];

/// Where to look. [`Places::of`] finds it out, and a test can say whatever it wants.
#[derive(Clone)]
pub struct Places {
    /// The home of the user.
    pub home: PathBuf,
    /// `~/.claude`, or what `CLAUDE_CONFIG_DIR` says.
    pub config: PathBuf,
    /// `~/.claude.json`, or the one inside of `CLAUDE_CONFIG_DIR`.
    pub global: PathBuf,
    /// The folder where an organisation leaves its settings.
    pub managed: PathBuf,
    /// The preferences that a configuration profile leaves on a Mac.
    pub preferences: Vec<PathBuf>,
    /// The folder where the session would start.
    pub project: PathBuf,
    /// The top of its Git checkout.
    pub root: Option<PathBuf>,
    /// The top of the main checkout, if that one is a worktree. If not, the same.
    pub main: Option<PathBuf>,
    /// What `--settings` would be given: a file, or the JSON itself.
    pub said: Option<String>,
    /// The variables that Claude Code would start with. They are never shown.
    pub environment: BTreeMap<String, String>,
}

impl Places {
    /// The places of whoever has these variables, for a session that starts in `project`. With `home`, those of somebody
    /// else, and then nothing of this computer is looked at.
    pub fn of(project: &Path, home: Option<&Path>, environment: BTreeMap<String, String>) -> anyhow::Result<Self> {
        let set = |name: &str| environment.get(name).filter(|value| !value.is_empty()).map(PathBuf::from);
        let elsewhere = home.is_some();
        let Some(home) = home.map(Path::to_owned).or_else(|| set("HOME")) else {
            bail!("nobody says where the home is: set HOME, or use --home");
        };
        // The names that the system gives, so that two paths to one folder are the same.
        let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        let home = real(&home);
        let project = std::fs::canonicalize(project).with_context(|| format!("the project {}", project.display()))?;
        if !project.is_dir() {
            bail!("the project {} is not a folder", project.display());
        }
        let moved = set("CLAUDE_CONFIG_DIR").filter(|_| !elsewhere).map(|folder| real(&folder));
        let (config, global) = match moved {
            Some(folder) => (folder.clone(), folder.join(".claude.json")),
            None => (home.join(".claude"), home.join(".claude.json")),
        };
        let mac = cfg!(target_os = "macos");
        let managed =
            if mac { "/Library/Application Support/ClaudeCode".into() } else { PathBuf::from("/etc/claude-code") };
        let mut preferences = Vec::new();
        if mac && !elsewhere {
            let folder = Path::new("/Library/Managed Preferences");
            preferences.extend(environment.get("USER").map(|user| folder.join(user)));
            preferences.push(folder.to_owned());
            preferences.iter_mut().for_each(|folder| folder.push("com.anthropic.claudecode.plist"));
        }
        let (root, main) = checkout(&project);
        Ok(Self { home, config, global, managed, preferences, project, root, main, said: None, environment })
    }

    /// `.claude/settings.local.json`, which is of the main checkout and not of each worktree.
    pub fn local_settings(&self) -> PathBuf {
        let mine = rustix::process::getuid().as_raw();
        let theirs = |folder: &&PathBuf| std::fs::metadata(folder).is_ok_and(|about| about.uid() == mine);
        let folder = self.main.as_ref().filter(|main| **main != self.home).filter(theirs);
        folder.unwrap_or(&self.project).join(".claude/settings.local.json")
    }

    /// What Claude Code calls this project in its own folders: the path of its main checkout, with dashes.
    pub fn project_key(&self) -> String {
        if let Some(name) = self.environment.get("CLAUDE_CODE_PROJECT_DIR_NAME").filter(|name| !name.is_empty()) {
            return name.clone();
        }
        let folder = self.main.as_ref().unwrap_or(&self.project).to_string_lossy();
        folder.chars().map(|one| if one.is_ascii_alphanumeric() { one } else { '-' }).collect()
    }

    /// From the highest folder down to the project.
    pub fn above(&self) -> Vec<PathBuf> {
        let mut all: Vec<_> =
            self.project.ancestors().filter(|folder| folder.parent().is_some()).map(Path::to_owned).collect();
        all.reverse();
        all
    }

    /// A path as we show it: from the project, from the home, or whole.
    pub fn show(&self, path: &Path) -> String {
        if let Ok(rest) = path.strip_prefix(&self.project) {
            return if rest.as_os_str().is_empty() { ".".to_owned() } else { format!("./{}", rest.display()) };
        }
        match path.strip_prefix(&self.home) {
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => path.display().to_string(),
        }
    }

    /// A path that somebody wrote in one of the files: from the home, from the root, or from `from`.
    pub fn resolve(&self, written: &str, from: &Path) -> PathBuf {
        match written.strip_prefix("~/") {
            Some(rest) => self.home.join(rest),
            None => from.join(written),
        }
    }
}

/// The top of the checkout where a folder is, and that of its main one.
fn checkout(folder: &Path) -> (Option<PathBuf>, Option<PathBuf>) {
    let Some(root) = folder.ancestors().find(|folder| folder.join(".git").exists()) else { return (None, None) };
    let git = root.join(".git");
    let main = std::fs::read_to_string(&git).ok().filter(|_| git.is_file()).and_then(|text| {
        // `gitdir: /main/.git/worktrees/name`. That of a submodule has no `worktrees`, and is a checkout of its own.
        let folder = root.join(text.strip_prefix("gitdir:")?.trim());
        let trees = folder.parent().filter(|trees| trees.ends_with(".git/worktrees"))?;
        std::fs::canonicalize(trees.parent()?.parent()?).ok()
    });
    (Some(root.to_owned()), Some(main.unwrap_or_else(|| root.to_owned())))
}

/// A file that was read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileSeen {
    /// Where it is.
    pub file: String,
    /// How large it is.
    pub bytes: u64,
    /// Its fingerprint with the key of this lab, so that nobody can guess what a small file says. Only in an export.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
}

/// Something that is not as it should.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Problem {
    /// In which file.
    pub file: String,
    /// What.
    pub what: String,
}

/// Reads files, and remembers which.
pub(crate) struct Reader<'a> {
    pub places: &'a Places,
    sealer: Option<&'a Sealer>,
    pub seen: BTreeMap<PathBuf, FileSeen>,
    pub problems: BTreeSet<Problem>,
    nested: Option<Vec<PathBuf>>,
}

impl<'a> Reader<'a> {
    pub fn new(places: &'a Places, sealer: Option<&'a Sealer>) -> Self {
        Self { places, sealer, seen: BTreeMap::new(), problems: BTreeSet::new(), nested: None }
    }

    pub fn problem(&mut self, path: &Path, what: impl Into<String>) {
        self.problems.insert(Problem { file: self.places.show(path), what: what.into() });
    }

    /// What a file has. Nothing if there is none. If it cannot be read, that is a problem and is said.
    pub fn bytes(&mut self, path: &Path, most: u64) -> Option<Vec<u8>> {
        let about = std::fs::metadata(path).ok()?;
        // Reading a pipe would wait for ever.
        if !about.is_file() {
            return None;
        }
        if about.len() > most {
            self.problem(path, format!("it has {} bytes, and we read up to {most}", about.len()));
            return None;
        }
        match std::fs::read(path) {
            Ok(bytes) => {
                let fingerprint = self.sealer.map(|sealer| sealer.fingerprint(&bytes));
                let seen = FileSeen { file: self.places.show(path), bytes: bytes.len() as u64, fingerprint };
                self.seen.insert(path.to_owned(), seen);
                Some(bytes)
            }
            Err(problem) => {
                self.problem(path, format!("it cannot be read: {}", problem.kind()));
                None
            }
        }
    }

    pub fn text(&mut self, path: &Path) -> Option<String> {
        self.bytes(path, MOST).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Strict JSON, as Claude Code reads it.
    pub fn json(&mut self, path: &Path) -> Result<Option<Value>, String> {
        let Some(bytes) = self.bytes(path, MOST_JSON) else { return Ok(None) };
        serde_json::from_slice(&bytes).map(Some).map_err(|problem| {
            // Only where and of which kind: the message can have a piece of the file.
            let what = format!("it is not JSON (line {}, column {})", problem.line(), problem.column());
            self.problem(path, what.clone());
            what
        })
    }

    /// What is in a folder, by name.
    pub fn list(&self, folder: &Path) -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
        let mut all: Vec<_> = entries.take(MOST_ENTRIES).filter_map(|entry| Some(entry.ok()?.path())).collect();
        all.sort();
        all
    }

    /// The files with this ending in a folder and in those inside of it. Links are followed, and no folder twice.
    pub fn tree(&self, folder: &Path, ending: &str) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut visited = BTreeSet::new();
        let mut left = vec![(folder.to_owned(), 0)];
        while let Some((folder, depth)) = left.pop() {
            let new = std::fs::canonicalize(&folder).is_ok_and(|real| visited.insert(real));
            if !new || depth > DEEPEST || found.len() > MOST_ENTRIES {
                continue;
            }
            for path in self.list(&folder) {
                if path.is_dir() {
                    left.push((path, depth + 1));
                } else if path.extension().is_some_and(|one| one == ending) {
                    found.push(path);
                }
            }
        }
        found.sort();
        found
    }

    /// The folders below the project that have something for Claude Code of their own.
    pub fn nested(&mut self) -> Vec<PathBuf> {
        if let Some(nested) = &self.nested {
            return nested.clone();
        }
        let ours = ["CLAUDE.md", "CLAUDE.local.md", "AGENTS.md", ".claude"];
        let mut nested = Vec::new();
        let mut left = vec![(self.places.project.clone(), 0)];
        let mut looked = 0;
        while let Some((folder, depth)) = left.pop() {
            let Ok(entries) = std::fs::read_dir(&folder) else { continue };
            let mut has = false;
            for entry in entries.flatten() {
                looked += 1;
                let name = entry.file_name();
                let name = name.to_string_lossy();
                has |= ours.contains(&&*name);
                // Links are not followed: they can lead out of the project, or in circles.
                let folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
                if folder && depth < DEEPEST && name != ".claude" && !SKIPPED.contains(&&*name) {
                    left.push((entry.path(), depth + 1));
                }
            }
            if has && folder != self.places.project {
                nested.push(folder);
            }
            if looked > MOST_ENTRIES {
                let project = self.places.project.clone();
                self.problem(&project, format!("it is large: only {MOST_ENTRIES} of its entries were looked at"));
                break;
            }
        }
        nested.sort();
        self.nested = Some(nested.clone());
        nested
    }
}

/// Who says something.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Origin {
    /// An organisation, for everybody on this computer.
    Managed,
    /// `--settings`.
    CommandLine,
    /// `.claude/settings.local.json`, and what is of one person in one project.
    Local,
    /// What a project shares.
    Project,
    /// What is of the user, everywhere.
    User,
    /// A plugin, by its name.
    Plugin(String),
    /// `~/.claude.json`.
    Global,
    /// The variables that a session starts with.
    Environment,
}

impl std::fmt::Display for Origin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Managed => f.pad("managed"),
            Self::CommandLine => f.pad("command line"),
            Self::Local => f.pad("local"),
            Self::Project => f.pad("project"),
            Self::User => f.pad("user"),
            Self::Plugin(name) => f.pad(&format!("plugin {}", clean::text(name))),
            Self::Global => f.pad("~/.claude.json"),
            Self::Environment => f.pad("environment"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worktree_shares_what_is_of_its_main_checkout() {
        let folder = tempfile::tempdir().unwrap();
        let top = std::fs::canonicalize(folder.path()).unwrap();
        let (main, tree) = (top.join("main"), top.join("tree/sub"));
        std::fs::create_dir_all(main.join(".git/worktrees/tree")).unwrap();
        std::fs::create_dir_all(&tree).unwrap();
        let link = format!("gitdir: {}\n", main.join(".git/worktrees/tree").display());
        std::fs::write(top.join("tree/.git"), link).unwrap();
        let places = Places::of(&tree, Some(&top), BTreeMap::new()).unwrap();
        assert_eq!(places.root, Some(top.join("tree")));
        assert_eq!(places.main, Some(main.clone()));
        assert_eq!(places.local_settings(), main.join(".claude/settings.local.json"));
        assert!(places.project_key().ends_with("-main"), "{}", places.project_key());
        assert_eq!(places.above().last(), Some(&tree));
        assert_eq!(places.show(&tree.join("a.md")), "./a.md");
        assert_eq!(places.show(&main), "~/main");

        // Outside of Git, and when the home itself is a checkout, it stays in the folder.
        let home = Places::of(&main, Some(&main), BTreeMap::new()).unwrap();
        assert_eq!(home.local_settings(), main.join(".claude/settings.local.json"));
    }

    #[test]
    fn only_regular_files_of_some_size_are_read() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places::of(folder.path(), Some(folder.path()), BTreeMap::new()).unwrap();
        let mut reader = Reader::new(&places, None);
        let file = places.project.join("a.json");
        std::fs::write(&file, "{\"a\": 1, // no\n}").unwrap();
        assert_eq!(reader.bytes(&places.project, 10), None);
        assert_eq!(reader.bytes(&file, 3), None);
        assert!(reader.json(&file).unwrap_err().contains("line 1"));
        assert_eq!(reader.json(&places.project.join("none")), Ok(None));
        assert_eq!(reader.problems.len(), 2);
        assert_eq!(reader.seen.len(), 1);
    }

    #[test]
    fn folders_that_go_in_circles_are_walked_once() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places::of(folder.path(), Some(folder.path()), BTreeMap::new()).unwrap();
        let inside = places.project.join("rules/deep");
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::write(inside.join("a.md"), "x").unwrap();
        std::os::unix::fs::symlink(places.project.join("rules"), inside.join("again")).unwrap();
        let reader = Reader::new(&places, None);
        assert_eq!(reader.tree(&places.project.join("rules"), "md"), [inside.join("a.md")]);
    }
}
