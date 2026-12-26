//! What is there, and what is missing for each line of research. It only looks: it starts nothing and writes nothing.

use crate::register::{self, Register};
use crate::{init, siblings};
use lab_core::kept::{PLACES, Place, Rule};
use lab_core::lab::Lab;
use serde::Serialize;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// What each line of research needs, and what it can do more with.
const LINES: [(&str, &[&str], &[&str]); 13] = [
    ("hardware", &["cc-host"], &["powermetrics"]),
    ("terminal", &["cc-term", "zsh"], &["bash", "fish", "tmux", "ghostty", "rio"]),
    ("runtime", &["claude", "cc-bench", "cc-profiler"], &["node", "cc-sim"]),
    ("network", &["cc-net"], &["curl"]),
    ("tokens", &["claude", "cc-bench", "cc-prompt"], &["cc-sim"]),
    ("mcp", &["cc-mcp"], &["claude", "node", "uv"]),
    ("filesystem", &["cc-disk", "git"], &[]),
    ("build", &["cc-resources", "cc-cache", "cargo"], &["cargo-nextest", "sccache", "mold"]),
    ("distributed", &["cc-remote", "ssh"], &["rsync"]),
    ("observability", &["cc-profiler", "cc-report"], &["cc-past", "docker"]),
    ("prompts", &["claude", "cc-bench", "cc-prompt"], &[]),
    ("configuration", &["cc-audit", "claude"], &[]),
    ("tools", &["cc-index", "claude"], &["rg", "git"]),
];

/// How a thing is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum How {
    /// It is there.
    Good,
    /// It is not there, and one can work without it.
    Without,
    /// It is missing.
    Missing,
}

/// One thing that was looked at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Looked {
    /// What it is about: `lab`, or a line of research.
    pub about: &'static str,
    /// How it is.
    pub how: How,
    /// In words.
    pub what: String,
}

/// Looks at everything.
pub fn doctor(lab: &Lab) -> Vec<Looked> {
    let mut all = Vec::new();
    the_lab(lab, &mut |how, what: String| all.push(Looked { about: "lab", how, what }));
    for (line, needs, more) in LINES {
        let (there, missing): (Vec<_>, Vec<_>) = needs.iter().partition(|program| siblings::find(program).is_some());
        let without: Vec<_> = more.iter().filter(|program| siblings::find(program).is_none()).copied().collect();
        if missing.is_empty() {
            all.push(Looked { about: line, how: How::Good, what: format!("has {}", join(&there)) });
        } else {
            all.push(Looked { about: line, how: How::Missing, what: format!("needs {}", join(&missing)) });
        }
        if !without.is_empty() {
            all.push(Looked { about: line, how: How::Without, what: format!("could use {}", without.join(", ")) });
        }
    }
    all
}

fn join(all: &[&&str]) -> String {
    all.iter().map(|one| **one).collect::<Vec<_>>().join(", ")
}

fn the_lab(lab: &Lab, say: &mut impl FnMut(How, String)) {
    let root = lab.root();
    if root.join("lab.toml").is_file() {
        say(How::Good, format!("it is in {}", root.display()));
    } else {
        say(How::Missing, format!("there is no lab.toml in {}: `cc-lab init FOLDER`", root.display()));
    }
    for (path, what) in [
        (lab.experiments(), "what we want to know"),
        (lab.suites(), "the benchmarks"),
        (root.join("fixtures"), "the tasks"),
        (lab.decisions(), "what was decided"),
    ] {
        if !path.is_dir() {
            say(How::Missing, format!("{} is not there: {what}", path.display()));
        }
    }
    match Register::read(lab) {
        Ok(register) => {
            say(How::Good, format!("{} experiments can be read", register.all.len()));
            for (path, why) in register.problems {
                say(How::Missing, format!("{}: {why}", path.display()));
            }
        }
        Err(problem) => say(How::Missing, format!("{problem:#}")),
    }
    let (tasks, problems) = register::tasks(lab);
    let reserved = tasks.values().filter(|task| task.split == lab_core::task::Split::Reserved).count();
    let how = if tasks.is_empty() { How::Missing } else { How::Good };
    say(how, format!("{} tasks, and {reserved} of them are reserved", tasks.len()));
    for (path, why) in problems {
        say(How::Missing, format!("{}: {why}", path.display()));
    }
    if lab.config.approvers.is_empty() {
        say(How::Missing, "nobody can approve anything: `approvers` in lab.toml".into());
    }
    if lab.config.encrypt_to.is_empty() {
        say(How::Without, "nothing can be put away encrypted: `encrypt_to` in lab.toml".into());
    }
    let plain =
        |place: &&Place| matches!(place.rule, Rule::Cache(_) | Rule::Stays(_)) && root.join(place.path).exists();
    let plain: Vec<_> = PLACES.iter().filter(plain).map(|place| place.path).collect();
    if !plain.is_empty() {
        let plain = plain.join(", ");
        say(How::Without, format!("`cc-report archive` never encrypts these, so they are in plain text: {plain}"));
    }
    let ignored = std::fs::read_to_string(root.join(".gitignore")).unwrap_or_default();
    let open = init::not_ignored(&ignored);
    if !open.is_empty() {
        say(How::Missing, format!("Git could take what is private: .gitignore has no {}", open.join(", ")));
    }
    for folder in [lab.private(), lab.data()] {
        if let Some(mode) = others_can_enter(&folder) {
            say(How::Missing, format!("others on this computer can enter {} ({mode:o}): chmod 700", folder.display()));
        }
    }
}

fn others_can_enter(folder: &Path) -> Option<u32> {
    let mode = folder.metadata().ok()?.permissions().mode() & 0o777;
    (mode & 0o077 != 0).then_some(mode)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_changes_nothing_and_says_what_is_missing() {
        let place = tempfile::tempdir().unwrap();
        let lab = Lab::open(place.path()).unwrap();
        let said =
            |all: &[Looked], text: &str| all.iter().any(|one| one.how == How::Missing && one.what.contains(text));
        let all = doctor(&lab);
        for missing in ["no lab.toml", "suites is not there", "0 tasks", "approvers", "/private"] {
            assert!(said(&all, missing), "{missing}: {all:?}");
        }
        assert_eq!(std::fs::read_dir(place.path()).unwrap().count(), 0);

        crate::init::init(place.path(), None, false).unwrap();
        std::fs::create_dir(lab.data().join("cache")).unwrap();
        std::fs::set_permissions(lab.private(), PermissionsExt::from_mode(0o755)).unwrap();
        let all = doctor(&lab);
        assert!(!said(&all, "lab.toml in") && !said(&all, ".gitignore") && said(&all, "(755)"), "{all:?}");
        assert!(all.iter().any(|one| one.what.contains("in plain text: data/cache")), "{all:?}");
    }

    #[test]
    fn every_line_of_research_is_there() {
        for (line, needs, _) in LINES {
            assert!(serde_json::from_value::<lab_core::experiment::Line>(line.into()).is_ok(), "{line}");
            assert!(!needs.is_empty());
        }
    }
}
