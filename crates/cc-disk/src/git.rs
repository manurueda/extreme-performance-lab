//! Asking Git.

use crate::run::{Ended, run};
use crate::stop;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// How long we wait for one command. A checkout of something enormous fits in it.
const LIMIT: Duration = Duration::from_secs(1800);

/// How often, and how long after, we ask again when Git finds a worktree that somebody else is making.
const HALF_MADE: (u32, Duration) = (100, Duration::from_millis(20));

/// A folder where Git works.
#[derive(Debug, Clone)]
pub struct Git {
    folder: PathBuf,
    /// Whether it is ours: then no hook of anybody runs, and Git does not tidy up while we measure.
    ours: bool,
}

impl Git {
    /// Somebody's repository or worktree.
    pub fn at(folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into(), ours: false }
    }

    /// The folder where it works.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The same way of working, in another folder.
    pub fn there(&self, folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into(), ours: self.ours }
    }

    /// A repository to measure with, that takes its objects from this one and changes nothing of it.
    ///
    /// `git worktree add` and `sparse-checkout` write into the repository that they work on, so what measures them does
    /// not work on yours.
    pub fn copy_to(&self, folder: &Path) -> anyhow::Result<Self> {
        let head = self.ask(["rev-parse", "--verify", "HEAD^{commit}"])?.text();
        let from = self.ask(["rev-parse", "--show-toplevel"])?.text();
        let ours = Self { folder: folder.to_owned(), ours: true };
        let parent = folder.parent().unwrap_or(folder);
        let clone = [OsStr::new("clone"), "--quiet".as_ref(), "--shared".as_ref(), "--no-checkout".as_ref()];
        ours.there(parent).ask(clone.into_iter().chain([OsStr::new(&from), folder.as_os_str()]))?;
        // With the commit that is there and not with a branch, that another worktree would not be able to have.
        ours.ask(["update-ref", "--no-deref", "HEAD", &head])?;
        Ok(ours)
    }

    /// Runs one command, that has to end well.
    pub fn ask<A: AsRef<OsStr>>(&self, arguments: impl IntoIterator<Item = A>) -> anyhow::Result<Ended> {
        let arguments: Vec<_> = arguments.into_iter().map(|one| one.as_ref().to_owned()).collect();
        let what = arguments.iter().find(|one| !one.as_encoded_bytes().starts_with(b"-"));
        let what = format!("git {}", what.map_or("".into(), |one| one.to_string_lossy()));
        self.try_ask(&arguments)?.good(&what)
    }

    /// Runs one command, however it ends.
    ///
    /// `git worktree` looks at all the worktrees before it does anything, and it gives up if somebody is making one at that
    /// moment. With several agents that happens, so then we ask again, and the time that it says is that of all of it.
    pub fn try_ask<A: AsRef<OsStr>>(&self, arguments: impl IntoIterator<Item = A>) -> anyhow::Result<Ended> {
        let arguments: Vec<_> = arguments.into_iter().map(|one| one.as_ref().to_owned()).collect();
        let start = Instant::now();
        let mut ended = self.once(&arguments)?;
        let looks_at_all = arguments.first().is_some_and(|first| first == "worktree");
        let (mut times, pause) = HALF_MADE;
        while looks_at_all && is_half_made(&ended) && times > 0 && !stop::asked() {
            times -= 1;
            stop::wait(pause);
            ended = self.once(&arguments)?;
            ended.took = start.elapsed();
        }
        Ok(ended)
    }

    fn once(&self, arguments: &[OsString]) -> anyhow::Result<Ended> {
        let mut command = Command::new("git");
        command.arg("-C").arg(&self.folder);
        if self.ours {
            command.args(["-c", "core.hooksPath=/dev/null", "-c", "gc.auto=0", "-c", "maintenance.auto=false"]);
            command.args(["-c", "core.fsmonitor=false", "-c", "advice.detachedHead=false"]);
        }
        command.args(arguments);
        // Whoever starts us from a hook of Git has these, and they would send us to another repository.
        for name in
            ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR", "GIT_PREFIX", "GIT_OBJECT_DIRECTORY"]
        {
            command.env_remove(name);
        }
        command.env("GIT_TERMINAL_PROMPT", "0").env("LC_ALL", "C");
        run(&mut command, LIMIT)
    }

    /// Whether the folder is inside of a worktree of Git.
    pub fn is_there(&self) -> bool {
        self.try_ask(["rev-parse", "--is-inside-work-tree"]).is_ok_and(|ended| ended.text() == "true")
    }
}

/// Whether Git gave up because the worktree of somebody else has its folder and not yet what goes in it. It has done nothing
/// then. It speaks English to us.
fn is_half_made(ended: &Ended) -> bool {
    !ended.status.success() && ended.err.contains("failed to read") && ended.err.contains("commondir")
}

/// What is between the zeros of a list that Git writes with `-z`.
pub fn fields(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes.split(|byte| *byte == 0).filter(|field| !field.is_empty())
}

/// A path as Git writes it.
pub fn path(bytes: &[u8]) -> &Path {
    use std::os::unix::ffi::OsStrExt;
    Path::new(OsStr::from_bytes(bytes))
}
