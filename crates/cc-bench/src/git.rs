//! Git, always the same: without the configuration of whoever is here, and without asking anybody anything.

use crate::program;
use crate::stop::Stop;
use anyhow::{Context, Result, bail};
use lab_core::private::{scrub, sha256};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// How long something may take that does not leave this computer.
const LOCAL: Duration = Duration::from_secs(300);
/// How long a repository may take to come.
const FETCH: Duration = Duration::from_secs(1800);

/// The day of every commit that we make, so that the same files are always the same commit.
const DAY: &str = "2026-01-01T00:00:00Z";

/// Git in this folder.
pub fn git(folder: &Path) -> Command {
    let mut git = Command::new("git");
    git.current_dir(folder);
    clean(&mut git);
    git
}

/// Takes away what the environment says to Git, and gives it what makes it the same everywhere.
fn clean(git: &mut Command) {
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_") {
            git.env_remove(name);
        }
    }
    git.env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C");
}

fn ask(mut git: Command, words: &[&str], stop: &Stop) -> Result<String> {
    git.args(words);
    program::answer(git, LOCAL, stop)
}

/// Makes a repository of what is in this folder, with one commit that has everything, and says which one it is. It has
/// no remote, and the same files always give the same commit.
pub fn begin(folder: &Path, stop: &Stop) -> Result<String> {
    ask(git(folder), &["init", "--quiet", "--template=", "--initial-branch=main"], stop)?;
    // Whoever works here needs a name to commit with, and nothing of ours should start by itself.
    for (name, value) in [
        ("user.name", "Lab"),
        ("user.email", "lab@example.invalid"),
        ("commit.gpgsign", "false"),
        ("core.hooksPath", "/dev/null"),
        ("core.fsmonitor", "false"),
        ("gc.auto", "0"),
        ("maintenance.auto", "false"),
    ] {
        ask(git(folder), &["config", name, value], stop)?;
    }
    // Also what a `.gitignore` leaves out: it is part of the beginning, and somebody put it there.
    ask(git(folder), &["add", "--all", "--force"], stop)?;
    let mut commit = git(folder);
    commit.env("GIT_AUTHOR_DATE", DAY).env("GIT_COMMITTER_DATE", DAY);
    ask(commit, &["commit", "--quiet", "--allow-empty", "--message=The beginning"], stop)?;
    ask(git(folder), &["rev-parse", "HEAD"], stop)
}

/// What is not as in the last commit, without what `.gitignore` leaves out.
pub fn changed(folder: &Path, stop: &Stop) -> Result<Vec<String>> {
    let said = ask(git(folder), &["status", "--porcelain", "--untracked-files=all"], stop)?;
    Ok(said.lines().map(|line| line.get(3..).unwrap_or(line).to_owned()).collect())
}

/// Everything that has changed since a commit, as a patch in this file. What `.gitignore` leaves out is not in it.
pub fn patch(folder: &Path, since: &str, to: &Path, stop: &Stop) -> Result<()> {
    // With an index of its own: the one of the copy is of whoever worked there.
    let index = tempfile::tempdir()?;
    let with_index = || {
        let mut git = git(folder);
        git.env("GIT_INDEX_FILE", index.path().join("index"));
        git
    };
    ask(with_index(), &["read-tree", since], stop)?;
    ask(with_index(), &["add", "--all"], stop)?;
    let mut diff = with_index();
    diff.args(["diff", "--cached", "--binary", "--no-color", "--no-ext-diff", since]);
    let (out, err) = (std::fs::File::create(to)?, tempfile::tempfile()?);
    let ended = program::run(diff, out, err, LOCAL, stop)?;
    if !ended.how.ok() {
        bail!("`git diff` {}", ended.how);
    }
    Ok(())
}

/// Changes the files in this folder as a patch says, whether it is in a repository or not.
pub fn apply(folder: &Path, patch: &Path, stop: &Stop) -> Result<()> {
    let mut git = git(folder);
    git.args(["apply", "--whitespace=nowarn"]).arg(patch);
    program::answer(git, LOCAL, stop).map(drop)
}

/// The repositories that tasks begin from, kept here so that nobody waits for the network twice.
#[derive(Debug, Clone)]
pub struct Kept {
    folder: PathBuf,
}

impl Kept {
    /// In this folder.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into() }
    }

    /// Puts the files of a commit into a folder, and brings the commit first if it is not here.
    pub fn files(&self, url: &str, commit: &str, to: &Path, stop: &Stop) -> Result<()> {
        if url.starts_with('-') {
            bail!("`{url}` is not where a repository is");
        }
        let here = self.folder.join(&sha256(url.as_bytes())[..16]);
        std::fs::create_dir_all(&here).with_context(|| format!("{} cannot be made", here.display()))?;
        let bare = || {
            let mut git = git(&here);
            git.arg("--git-dir=.");
            git
        };
        let has = || ask(bare(), &["cat-file", "-e", &format!("{commit}^{{tree}}")], stop).is_ok();
        if !here.join("HEAD").exists() {
            ask(git(&here), &["init", "--quiet", "--bare", "--template=", "."], stop)?;
        }
        if !has() {
            let mut fetch = bare();
            fetch.args(["fetch", "--quiet", "--no-tags", "--depth=1", "--", url, commit]);
            program::answer(fetch, FETCH, stop)
                .with_context(|| format!("the commit {commit} does not come from {}", scrub(url)))?;
        }
        std::fs::create_dir_all(to)?;
        let index = to.join(".cc-bench-index");
        let with_index = || {
            let mut git = bare();
            git.env("GIT_INDEX_FILE", &index);
            git
        };
        ask(with_index(), &["read-tree", commit], stop)?;
        let others = ask(with_index(), &["ls-files", "--stage"], stop)?;
        if let Some(module) = others.lines().find(|line| line.starts_with("160000")) {
            let name = module.split('\t').nth(1).unwrap_or_default();
            bail!("`{name}` is another repository inside of that one, and a task has to say where it is");
        }
        let mut write = with_index();
        write.arg("--work-tree").arg(to);
        ask(write, &["checkout-index", "--all", "--force"], stop)?;
        crate::files::remove(&index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_same_files_are_the_same_commit() {
        let stop = Stop::default();
        let make = || {
            let folder = tempfile::tempdir().unwrap();
            fs::write(folder.path().join("a.txt"), "a").unwrap();
            fs::write(folder.path().join(".gitignore"), "*.lock\nout/\n").unwrap();
            fs::write(folder.path().join("b.lock"), "b").unwrap();
            let commit = begin(folder.path(), &stop).unwrap();
            (folder, commit)
        };
        let ((one, first), (_other, second)) = (make(), make());
        assert_eq!(first, second);
        assert_eq!(first.len(), 40);
        assert_eq!(changed(one.path(), &stop).unwrap(), Vec::<String>::new());
        fs::create_dir(one.path().join("out")).unwrap();
        fs::write(one.path().join("out/x"), "").unwrap();
        fs::write(one.path().join("b.lock"), "changed").unwrap();
        fs::write(one.path().join("new"), "").unwrap();
        assert_eq!(changed(one.path(), &stop).unwrap(), ["b.lock", "new"]);
        assert_eq!(ask(git(one.path()), &["remote"], &stop).unwrap(), "");
    }

    #[test]
    fn a_commit_comes_once_and_leaves_no_history() {
        let stop = Stop::default();
        let (source, kept, to) =
            (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        fs::create_dir(source.path().join("src")).unwrap();
        fs::write(source.path().join("src/a.txt"), "as it was").unwrap();
        let commit = begin(source.path(), &stop).unwrap();
        // Later there is more, and nobody should see it.
        fs::write(source.path().join("src/a.txt"), "as it will be").unwrap();
        ask(git(source.path()), &["commit", "--quiet", "--all", "--message=The answer"], &stop).unwrap();
        let url = format!("file://{}", source.path().display());
        let kept = Kept::new(kept.path());
        kept.files(&url, &commit, to.path(), &stop).unwrap();
        assert_eq!(fs::read_to_string(to.path().join("src/a.txt")).unwrap(), "as it was");
        assert_eq!(crate::files::walk(to.path()).unwrap().len(), 2);
        // The second time nobody asks where it came from.
        drop(source);
        let again = tempfile::tempdir().unwrap();
        kept.files(&url, &commit, again.path(), &stop).unwrap();
        assert!(again.path().join("src/a.txt").exists());
        let problem = kept.files(&url, &"0".repeat(40), again.path(), &stop).unwrap_err();
        assert!(problem.to_string().contains("does not come"), "{problem:#}");
    }
}
