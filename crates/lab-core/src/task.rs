//! A piece of work for Claude Code, and the tests that decide whether it is done.
//!
//! A task is a folder with a `task.toml`. Everything that decides is in there and frozen before anybody optimises
//! anything: where the work begins, what is asked, how long it may take, and the checks. Claude Code gets a copy of the
//! beginning, and never sees the checks that are hidden.

use crate::Error;
use crate::experiment::Level;
use crate::id::TaskId;
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

/// A piece of work.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    /// Its name, such as `EP-01`.
    pub id: TaskId,
    /// What it is, in one line. Claude Code does not see it.
    pub title: String,
    /// How large it is.
    pub size: Size,
    /// Whether anybody may look at its results while they optimise.
    pub split: Split,
    /// The file with what is asked, in the folder of the task.
    #[serde(default = "prompt_file")]
    pub prompt: PathBuf,
    /// Where the work begins.
    pub start: Vec<Start>,
    /// What to run in the copy before the clock starts, such as downloading dependencies.
    #[serde(default, rename = "setup")]
    pub setup: Vec<Step>,
    /// What decides whether it is done. All of them have to pass.
    #[serde(rename = "check")]
    pub checks: Vec<Check>,
    /// A way to do the work, as a patch over the beginning. It proves that the checks can pass, and that they do not
    /// pass without the work. Nobody shows it to Claude Code.
    #[serde(default)]
    pub reference: Option<PathBuf>,
    /// A file of the copy with the MCP servers that the work needs, such as `.mcp.json`. Claude Code gets them in every
    /// arm, because nobody is there to approve them, and a run where one was not connected is not valid.
    #[serde(default)]
    pub servers: Option<PathBuf>,
    /// How long it may take. An experiment can say something else, for all its arms.
    pub timeout_s: f64,
    /// How much its checks say about the quality of the work.
    #[serde(default = "medium")]
    pub confidence: Level,
    /// Where it is.
    #[serde(skip)]
    pub folder: PathBuf,
}

fn prompt_file() -> PathBuf {
    "prompt.md".into()
}

fn medium() -> Level {
    Level::Medium
}

/// How large a task is, by what it takes somebody who knows the code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    /// Minutes.
    Small,
    /// Hours.
    Medium,
    /// Days.
    Large,
}

/// Which half of the tasks it is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Split {
    /// To develop with. Whoever optimises looks at these.
    Development,
    /// Kept apart, to find out whether what we learnt is good for something else. Only the last confirmation runs them.
    Reserved,
}

/// One of the folders where the work begins. Most tasks have one, and it is the working directory.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "from", rename_all = "lowercase", deny_unknown_fields)]
pub enum Start {
    /// Files that are in the folder of the task.
    Folder {
        /// Which folder.
        path: PathBuf,
        /// What it is called in the copy. Nothing: it is the working directory itself.
        #[serde(default)]
        to: PathBuf,
    },
    /// A commit of a repository that everybody can read.
    Git {
        /// Where the repository is.
        url: String,
        /// The whole name of the commit. A branch moves, and a commit does not.
        commit: String,
        /// What it is called in the copy.
        #[serde(default)]
        to: PathBuf,
    },
}

impl Start {
    /// What it is called in the copy.
    pub fn to(&self) -> &Path {
        match self {
            Self::Folder { to, .. } | Self::Git { to, .. } => to,
        }
    }
}

/// Something to run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// The program and its arguments, without any shell in between.
    pub command: Vec<String>,
    /// In which folder of the copy.
    #[serde(default)]
    pub in_folder: PathBuf,
    /// How long it may take.
    #[serde(default = "ten_minutes")]
    pub timeout_s: f64,
}

fn ten_minutes() -> f64 {
    600.0
}

/// Something that the work has to pass.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    /// Its name.
    pub name: String,
    /// The program and its arguments. It passes if it ends with 0.
    pub command: Vec<String>,
    /// In which folder of the copy.
    #[serde(default)]
    pub in_folder: PathBuf,
    /// A folder of the task that is put over the copy just before, and that Claude Code never sees: the hidden tests.
    /// What was there with the same name is replaced, so nobody passes by changing a test.
    #[serde(default)]
    pub hidden: Option<PathBuf>,
    /// How long it may take.
    #[serde(default = "ten_minutes")]
    pub timeout_s: f64,
    /// Whether failing it blocks a candidate by itself, however fast it is: security, integrity of the data.
    #[serde(default)]
    pub critical: bool,
}

impl Task {
    /// Reads the task in this folder.
    pub fn read(folder: &Path) -> Result<Self, Error> {
        let path = folder.join("task.toml");
        let mut task: Self = crate::read_toml(&path)?;
        task.folder = folder.to_owned();
        let problems = task.problems();
        if problems.is_empty() { Ok(task) } else { Err(Error::content(path, problems.join("; "))) }
    }

    /// What is asked.
    pub fn prompt(&self) -> Result<String, Error> {
        let path = self.folder.join(&self.prompt);
        std::fs::read_to_string(&path).map_err(|source| Error::file(path, source))
    }

    /// Why it cannot be used as it is written. Nothing if it can.
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let mut say = |wrong: bool, what: String| {
            if wrong {
                problems.push(what);
            }
        };
        say(self.id.as_str().trim().is_empty(), "it has no id".to_owned());
        say(self.start.is_empty(), "nobody says where the work begins".to_owned());
        say(self.checks.is_empty(), "without checks nobody knows whether it is done".to_owned());
        say(!crate::experiment::positive(self.timeout_s), "`timeout_s` has to be more than nothing".to_owned());
        say(
            self.start.iter().filter(|start| start.to().as_os_str().is_empty()).count() > 1,
            "two beginnings want to be the working directory".to_owned(),
        );
        if let Some(servers) = &self.servers {
            say(!inside(servers), format!("`{}` is outside of the copy", servers.display()));
        }
        for start in &self.start {
            say(!inside(start.to()), format!("`{}` is outside of the copy", start.to().display()));
            match start {
                Start::Folder { path, .. } => {
                    say(!inside(path), format!("`{}` is outside of the task", path.display()))
                }
                Start::Git { commit, .. } => {
                    let whole = commit.len() == 40 && commit.bytes().all(|byte| byte.is_ascii_hexdigit());
                    say(!whole, format!("`{commit}` is not the whole name of a commit"));
                }
            }
        }
        for step in &self.setup {
            say(step.command.is_empty(), "a step of the setup has no command".to_owned());
            say(!inside(&step.in_folder), format!("`{}` is outside of the copy", step.in_folder.display()));
        }
        for check in &self.checks {
            say(check.command.is_empty(), format!("the check `{}` has no command", check.name));
            say(!inside(&check.in_folder), format!("`{}` is outside of the copy", check.in_folder.display()));
            let hidden = check.hidden.as_deref().unwrap_or(Path::new(""));
            say(!inside(hidden), format!("`{}` is outside of the task", hidden.display()));
        }
        let names: std::collections::BTreeSet<_> = self.checks.iter().map(|check| &check.name).collect();
        say(names.len() != self.checks.len(), "two checks have the same name".to_owned());
        problems
    }
}

/// Whether a path stays inside of the folder that it is relative to.
fn inside(path: &Path) -> bool {
    path.components().all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TASK: &str = r#"
        id = "EP-01"
        title = "A feature in several modules"
        size = "small"
        split = "development"
        timeout_s = 900
        reference = "reference.patch"
        [[start]]
        from = "folder"
        path = "repo"
        [[check]]
        name = "hidden tests"
        command = ["cargo", "test", "--test", "hidden"]
        hidden = "hidden"
        critical = true
    "#;

    #[test]
    fn a_task_is_read_with_its_folder() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("task.toml"), TASK).unwrap();
        std::fs::write(folder.path().join("prompt.md"), "Do it.").unwrap();
        let task = Task::read(folder.path()).unwrap();
        assert_eq!(task.prompt().unwrap(), "Do it.");
        assert_eq!(task.checks[0].timeout_s, 600.0);
        assert!(task.checks[0].critical);
    }

    #[test]
    fn a_task_cannot_reach_outside_of_itself() {
        for (from, to) in [
            (r#"path = "repo""#, r#"path = "../repo""#),
            (r#"path = "repo""#, "path = \"repo\"\nto = \"/tmp\""),
            (r#"hidden = "hidden""#, r#"hidden = "a/../../b""#),
            ("timeout_s = 900", "timeout_s = 900\nservers = \"../.mcp.json\""),
        ] {
            let text = TASK.replace(from, to);
            let task: Task = toml::from_str(&text).unwrap();
            assert_eq!(task.problems().len(), 1, "{text}");
        }
    }

    #[test]
    fn a_branch_is_not_a_place_to_begin() {
        let text = TASK.replace(
            "from = \"folder\"\n        path = \"repo\"",
            "from = \"git\"\nurl = \"https://example.com/a\"\ncommit = \"main\"",
        );
        let task: Task = toml::from_str(&text).unwrap();
        assert!(task.problems()[0].contains("not the whole name"), "{:?}", task.problems());
    }
}
