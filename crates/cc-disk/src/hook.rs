//! The worktrees that Claude Code asks for, made by us.
//!
//! With the hooks `WorktreeCreate` and `WorktreeRemove`, Claude Code leaves to a program how a worktree comes and goes: that
//! of an agent with `isolation: worktree`, and that of `claude --worktree`. It gives an object on standard input. For a new
//! one it wants the path on standard output, and nothing else there. If the program fails, there is no worktree.

use crate::git::Git;
use crate::units::ms;
use crate::worktree::{self, New};
use anyhow::{Context as _, bail, ensure};
use lab_core::clock::{Clock as _, SystemClock};
use lab_core::event::{Body, Event, Source};
use lab_core::jsonl;
use serde::Deserialize;
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::time::Instant;

/// The variable that says where what a hook sees goes, when somebody measures.
const EVENTS: &str = "CC_LAB_EVENTS";
/// How we are called in there when a worktree has all that it was to have.
const WARM: &str = "cc-disk";
/// When it is there without something of that.
const COLD: &str = "cc-disk, cold";
/// When one goes, which nobody gains anything by.
const GONE: &str = "cc-disk, gone";

/// What Claude Code says to one of these hooks. It says more, that is not for us.
#[derive(Debug, Deserialize)]
#[serde(tag = "hook_event_name")]
pub enum Asked {
    /// A worktree is needed.
    WorktreeCreate {
        /// Where Claude Code works.
        cwd: PathBuf,
        /// How it is to be called.
        name: String,
    },
    /// One of them is not needed any more.
    WorktreeRemove {
        /// Which one.
        worktree_path: PathBuf,
    },
}

/// What came of it.
#[derive(Debug)]
pub enum Answer {
    /// The worktree is here.
    There(PathBuf),
    /// It is gone.
    Gone,
    /// It stays, for this reason.
    Stays(String),
}

/// Does what Claude Code asks. New worktrees go `inside` this folder, from the root of the repository. Without it, into one
/// next to the repository that is called like it with `.worktrees` behind: what is above a worktree also configures its
/// tools, so inside of the repository nothing would be warm.
pub fn answer(asked: &Asked, inside: Option<&Path>, new: &New) -> anyhow::Result<Answer> {
    match asked {
        Asked::WorktreeCreate { cwd, name } => create(cwd, name, inside, new).map(Answer::There),
        Asked::WorktreeRemove { worktree_path } => remove(worktree_path),
    }
}

fn create(cwd: &Path, name: &str, inside: Option<&Path>, new: &New) -> anyhow::Result<PathBuf> {
    let start = Instant::now();
    let is_plain = Path::new(name).components().all(|part| matches!(part, Component::Normal(_)));
    ensure!(!name.is_empty() && is_plain, "`{name}` cannot be the name of a worktree");
    let all = worktree::known(cwd)?;
    let main = &all.first().context("Git has no worktree here")?.path;
    let folder = match inside {
        Some(folder) => main.join(folder),
        None => {
            let mut beside: OsString = main.clone().into();
            beside.push(".worktrees");
            beside.into()
        }
    };
    std::fs::create_dir_all(&folder).with_context(|| format!("making {}", folder.display()))?;
    // Git says its paths without links, and they are compared.
    let to = folder.canonicalize().with_context(|| format!("finding {}", folder.display()))?.join(name);
    if all.iter().any(|one| one.path == to && !one.gone) {
        // Somebody goes on in one that was there, as with `claude --worktree NAME` for the second time.
        return Ok(to);
    }
    let new = New { branch: Some(branch(name)), ..new.clone() };
    let made = worktree::add(cwd, &to, &new);
    let cold: Vec<String> = made.iter().flat_map(|made| &made.warm).filter_map(why_cold).collect();
    for why in &cold {
        eprintln!("cc-disk: {why}");
    }
    // Whether somebody could write it down changes nothing for whoever waits for the worktree.
    if let Err(problem) =
        write_down("WorktreeCreate", if cold.is_empty() { WARM } else { COLD }, made.is_ok(), &cold, start)
    {
        eprintln!("cc-disk: {problem:#}");
    }
    Ok(made?.path)
}

fn why_cold(warm: &worktree::Warm) -> Option<String> {
    let why = warm.why_not.as_ref()?;
    Some(format!("{} was not brought: {why}", warm.folder.display()))
}

/// The branch has the name that Claude Code would give it.
fn branch(name: &str) -> String {
    format!("worktree-{}", name.replace('/', "+"))
}

fn remove(path: &Path) -> anyhow::Result<Answer> {
    let start = Instant::now();
    let all = worktree::known(path)?;
    let path = path.canonicalize().with_context(|| format!("finding {}", path.display()))?;
    let branch = all.iter().find(|one| one.path == path).and_then(|one| one.branch.clone());
    let main = Git::at(all.first().context("Git has no worktree here")?.path.clone());
    let answer = worktree::remove(&path)?;
    if !answer.removed {
        return Ok(Answer::Stays(answer.why_not.unwrap_or_else(|| "nobody knows why".to_owned())));
    }
    if let Some(branch) = branch.filter(|branch| branch.starts_with("worktree-")) {
        // Git does it only if its commits are somewhere else too.
        main.try_ask(["branch", "--quiet", "--delete", "--", &branch])?;
    }
    if let Err(problem) = write_down("WorktreeRemove", GONE, true, &[], start) {
        eprintln!("cc-disk: {problem:#}");
    }
    Ok(Answer::Gone)
}

/// For whoever measures: that this was used, how long it took, and why a worktree is not as warm as it was to be.
fn write_down(hook: &str, name: &str, ok: bool, cold: &[String], since: Instant) -> anyhow::Result<()> {
    let Some(file) = std::env::var_os(EVENTS).filter(|file| !file.is_empty()) else { return Ok(()) };
    let mut file = jsonl::Writer::open(file)?;
    let at = SystemClock.now();
    for why in cold {
        file.write(&Event::new(at, Source::Hook, Body::Note { text: format!("a worktree is cold: {why}") }))?;
    }
    let body = Body::HookFinished {
        hook_event: hook.to_owned(),
        name: Some(name.to_owned()),
        duration_ms: Some(ms(since.elapsed())),
        ok: Some(ok),
        blocked: None,
    };
    file.write(&Event::new(at, Source::Hook, body))?;
    Ok(())
}

/// Reads what Claude Code says.
pub fn read(input: impl std::io::Read) -> anyhow::Result<Asked> {
    /// Nobody has a name or a path that is longer.
    const MOST: u64 = 1 << 20;
    let mut text = String::new();
    let mut input = input.take(MOST + 1);
    std::io::Read::read_to_string(&mut input, &mut text).context("reading what the hook gets")?;
    if text.len() as u64 > MOST {
        bail!("what the hook gets is larger than 1 MiB");
    }
    serde_json::from_str(&text).context("this is not what Claude Code says to WorktreeCreate or WorktreeRemove")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_claude_code_says_is_read() {
        let asked = read(&br#"{"session_id": "s", "hook_event_name": "WorktreeCreate", "cwd": "/a", "name": "x"}"#[..]);
        assert!(matches!(asked.unwrap(), Asked::WorktreeCreate { name, .. } if name == "x"));
        let asked = read(&br#"{"hook_event_name": "WorktreeRemove", "cwd": "/a", "worktree_path": "/b"}"#[..]);
        assert!(matches!(asked.unwrap(), Asked::WorktreeRemove { worktree_path } if worktree_path == Path::new("/b")));
        for wrong in ["", "{", "{}", r#"{"hook_event_name": "Stop"}"#, r#"{"hook_event_name": "WorktreeCreate"}"#] {
            assert!(read(wrong.as_bytes()).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_name_does_not_lead_out_of_its_folder() {
        for wrong in ["", "..", "../x", "/x", "a/../../x", "."] {
            let said = create(Path::new("/no/such/folder"), wrong, None, &New::default()).unwrap_err().to_string();
            assert!(said.contains("cannot be the name"), "{wrong}: {said}");
        }
        assert_eq!(branch("fix/it"), "worktree-fix+it");
    }
}
