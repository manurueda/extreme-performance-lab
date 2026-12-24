//! Worktrees that are ready to work soon, and that are not removed with work inside.
//!
//! A worktree has files and an index of its own. Everything else of Git is one for all of them: objects, branches,
//! configuration, hooks and stashes. Cloning a folder of a build into it shares blocks and nothing else, so two builds
//! never write into the same folder.

use crate::git::{Git, fields, path};
use crate::tree::{self, Copied, How};
use crate::units::ms;
use anyhow::Context as _;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// What a worktree does not isolate, in the words that everybody who makes one reads.
pub const ISOLATION: &str = "its files are its own; the objects, branches, configuration, hooks and stashes of Git are the same for all worktrees";

/// The files that say with what a folder was built or installed, wherever they are in the repository.
const DECIDERS: &[&str] = &[
    // Rust. The manifests too: which features are on is in them, and not in the lock file.
    "Cargo.lock",
    "Cargo.toml",
    "rust-toolchain",
    "rust-toolchain.toml",
    // JavaScript.
    "package.json",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "pnpm-lock.yaml",
    "pnpm-workspace.yaml",
    "yarn.lock",
    ".yarnrc.yml",
    "bun.lock",
    "bun.lockb",
    "bunfig.toml",
    ".npmrc",
    ".nvmrc",
    ".node-version",
    // Others.
    "pyproject.toml",
    "poetry.lock",
    "uv.lock",
    "requirements.txt",
    ".python-version",
    "go.mod",
    "go.sum",
    "Gemfile.lock",
    ".ruby-version",
    "Package.swift",
    "Package.resolved",
    "Podfile.lock",
    "composer.lock",
    ".tool-versions",
    "mise.toml",
    "flake.lock",
];

/// Those that say exactly which versions, so that at least one of them has to be there.
const LOCKS: &[&str] = &[
    "Cargo.lock",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
    "poetry.lock",
    "uv.lock",
    "requirements.txt",
    "go.sum",
    "Gemfile.lock",
    "Package.resolved",
    "Podfile.lock",
    "composer.lock",
    "flake.lock",
];

/// What to make.
#[derive(Debug, Clone, Default)]
pub struct New {
    /// A new branch for it. Nothing: it is on no branch.
    pub branch: Option<String>,
    /// From which commit. Nothing: from the one of the repository.
    pub from: Option<String>,
    /// Only these folders, with the files that are next to them on the way up. Nothing: all.
    pub sparse: Vec<String>,
    /// Folders that Git ignores and that are to be there already, such as `target` or `node_modules`.
    pub warm: Vec<PathBuf>,
    /// More files that have to be the same for that.
    pub same: Vec<PathBuf>,
    /// Copy those folders byte by byte if the volume cannot share blocks.
    pub or_copy: bool,
}

/// A worktree that was just made.
#[derive(Debug, Clone, Serialize)]
pub struct Made {
    /// Where it is.
    pub path: PathBuf,
    /// Its commit.
    pub commit: String,
    /// Its branch, if it is on one.
    pub branch: Option<String>,
    /// How long Git took.
    pub git_ms: f64,
    /// How long everything took.
    pub whole_ms: f64,
    /// What happened with each folder that was to be there already.
    pub warm: Vec<Warm>,
    /// What whoever works in it has to know.
    pub notes: Vec<String>,
}

/// What happened with a folder that was to be there already.
#[derive(Debug, Clone, Serialize)]
pub struct Warm {
    /// Which one, from the root of the worktree.
    pub folder: PathBuf,
    /// What was copied, if it was.
    pub copied: Option<Copied>,
    /// Why it was not.
    pub why_not: Option<String>,
    /// How long it took, with the looking.
    pub took_ms: f64,
}

/// Makes a worktree. If something of Git fails, or somebody stops it, nothing stays. A folder that cannot be warm is
/// not a failure: the worktree is there without it, and says why.
pub fn add(repository: &Path, to: &Path, new: &New) -> anyhow::Result<Made> {
    let start = Instant::now();
    let git = Git::at(repository);
    let top = PathBuf::from(git.ask(["rev-parse", "--show-toplevel"])?.text());
    let git = Git::at(&top);
    for folder in new.warm.iter().chain(&new.same) {
        let inside = folder.components().all(|part| matches!(part, Component::Normal(_)));
        anyhow::ensure!(inside, "{} has to be a path from the root of the repository", folder.display());
        anyhow::ensure!(!folder.as_os_str().is_empty(), "a folder without a name");
    }
    anyhow::ensure!(std::fs::symlink_metadata(to).is_err(), "{} is there already", to.display());
    // Whole, because Git works in another folder than we do.
    let to = std::path::absolute(to).with_context(|| format!("finding {}", to.display()))?;
    let from = new.from.as_deref().unwrap_or("HEAD");
    anyhow::ensure!(!from.starts_with('-'), "{from} is not a commit");
    let commit = git.ask(["rev-parse", "--verify", "--end-of-options", &format!("{from}^{{commit}}")])?.text();

    if let Some(branch) = &new.branch {
        let there = git.try_ask(["show-ref", "--verify", "--quiet", &format!("refs/heads/{branch}")])?;
        anyhow::ensure!(!there.status.success(), "there is a branch {branch} already");
    }

    let mut arguments: Vec<&std::ffi::OsStr> = ["worktree", "add", "--quiet", "--detach"].map(AsRef::as_ref).into();
    if !new.sparse.is_empty() {
        arguments.push("--no-checkout".as_ref());
    }
    arguments.extend(["--".as_ref(), to.as_os_str(), commit.as_ref()]);
    if let Some(around) = to.parent() {
        std::fs::create_dir_all(around).with_context(|| format!("making {}", around.display()))?;
    }
    // The folder is ours only if we make it. Git takes an empty one, and if somebody has made theirs since we looked,
    // this fails before there is anything to undo.
    std::fs::create_dir(&to).with_context(|| format!("making {}", to.display()))?;
    let mut ours = false;
    let made = (|| {
        git.ask(&arguments)?;
        let there = git.there(&to);
        if let Some(branch) = &new.branch {
            // Not with `-b`: Git makes the branch before it looks at the other worktrees, and leaves it there if that goes
            // wrong. An empty old value is that nobody has made it meanwhile.
            let name = format!("refs/heads/{branch}");
            git.ask(["check-ref-format", "--branch", branch])?;
            git.ask(["update-ref", &name, &commit, ""])?;
            ours = true;
            there.ask(["symbolic-ref", "HEAD", &name])?;
        }
        if !new.sparse.is_empty() {
            let set = ["sparse-checkout", "set", "--cone", "--"].map(str::to_owned);
            there.ask(set.iter().chain(&new.sparse))?;
            there.ask(["checkout", "--quiet"])?;
        }
        let git_ms = ms(start.elapsed());
        let warm = new.warm.iter().map(|folder| warm(&git, &there, folder, new)).collect::<anyhow::Result<Vec<_>>>()?;
        Ok((git_ms, warm))
    })();
    let (git_ms, warm) = match made {
        Ok(made) => made,
        Err(problem) => {
            undo(&git, &to, new.branch.as_deref().filter(|_| ours), &commit);
            return Err(problem);
        }
    };
    let mut notes = vec![ISOLATION.to_owned()];
    if !new.sparse.is_empty() {
        notes.push(
            "it has only some folders, and Git wrote extensions.worktreeConfig into the configuration that all share"
                .into(),
        );
    }
    if let Some(shared) = std::env::var_os("CARGO_TARGET_DIR").filter(|folder| !folder.is_empty()) {
        let shared = Path::new(&shared).display();
        notes.push(format!(
            "CARGO_TARGET_DIR sends every build to {shared}: worktrees share it, and wait for each other"
        ));
    }
    if warm.iter().any(|one| one.copied.is_some() && one.folder.ends_with("target")) {
        notes.push("Cargo decides what of the build it can use: what it built from the paths of the other worktree, it may build again".into());
    }
    Ok(Made { path: to, commit, branch: new.branch.clone(), git_ms, whole_ms: ms(start.elapsed()), warm, notes })
}

/// Takes away what we began to make. Nobody has worked in it yet. The branch only comes here if it is of our making.
///
/// These are not started as the others are, because those end at once when somebody wants us to stop.
fn undo(git: &Git, to: &Path, branch: Option<&str>, commit: &str) {
    let ask = |arguments: &[&std::ffi::OsStr]| {
        let mut command = Command::new("git");
        command.arg("-C").arg(git.folder()).args(arguments);
        let _ = command.stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
    };
    // We made it, and nobody else.
    let _ = crate::scratch::remove_all(to);
    ask(&["worktree".as_ref(), "prune".as_ref()]);
    if let Some(branch) = branch {
        // Git does it only if the branch is still where we put it.
        let name = format!("refs/heads/{branch}");
        ask(&["update-ref".as_ref(), "-d".as_ref(), name.as_ref(), commit.as_ref()]);
    }
}

/// Brings one folder, if everything that decides what is in it is the same in both places.
fn warm(from: &Git, to: &Git, folder: &Path, new: &New) -> anyhow::Result<Warm> {
    let start = Instant::now();
    let (copied, why_not) = match bring(from, to, folder, new) {
        Ok(Ok(copied)) => (Some(copied), None),
        Ok(Err(why)) => (None, Some(why)),
        Err(problem) if crate::stop::asked() => return Err(problem),
        Err(problem) => (None, Some(format!("{problem:#}"))),
    };
    Ok(Warm { folder: folder.to_owned(), copied, why_not, took_ms: ms(start.elapsed()) })
}

/// The reason why not is inside, and what went wrong outside.
fn bring(from: &Git, to: &Git, folder: &Path, new: &New) -> anyhow::Result<Result<Copied, String>> {
    let (source, target) = (from.folder().join(folder), to.folder().join(folder));
    match std::fs::symlink_metadata(&source) {
        Err(_) => return Ok(Err("it is not in the repository that this one comes from".to_owned())),
        Ok(facts) if facts.is_symlink() => {
            return Ok(Err("it is a link, and the other worktree would write into the same folder".to_owned()));
        }
        Ok(facts) if !facts.is_dir() => return Ok(Err("it is not a folder".to_owned())),
        Ok(_) => {}
    }
    if !from.try_ask([os("check-ignore"), os("--quiet"), os("--"), folder.as_os_str()])?.status.success() {
        return Ok(Err("Git does not ignore it, so it is work and not something that can be made again".to_owned()));
    }
    if !from.ask([os("ls-files"), os("-z"), os("--"), folder.as_os_str()])?.out.is_empty() {
        return Ok(Err("Git has some of its files".to_owned()));
    }
    if std::fs::symlink_metadata(&target).is_ok() {
        return Ok(Err("the new worktree has one already".to_owned()));
    }
    if !target.parent().is_some_and(Path::is_dir) {
        return Ok(Err("the folder where it goes is not in the new worktree".to_owned()));
    }
    if source.join("pyvenv.cfg").exists() {
        return Ok(Err("it is an environment of Python, which has its own path written inside".to_owned()));
    }
    let names = match deciders(from, to, folder, &new.same)? {
        Ok(names) => names,
        Err(why) => return Ok(Err(why)),
    };
    if let Err(why) = same_tools(from.folder(), to.folder(), &source, &names)? {
        return Ok(Err(why));
    }

    let before = tree::look(&source)?;
    if let Some((link, _)) = before.whole_links.iter().find(|(_, says)| says.starts_with(from.folder())) {
        let link = link.strip_prefix(from.folder()).unwrap_or(link);
        return Ok(Err(format!("{} points into the other worktree, so both would share it", link.display())));
    }
    let how = if new.or_copy { How::CloneOrCopy } else { How::Clone };
    if how == How::CloneOrCopy {
        // It is for nothing if there is room for the clones, and if they turn out to be copies there has to be.
        crate::volume::Volume::of(to.folder())?.check_room(before.room)?;
    }
    let copied = match tree::copy(&source, &target, how) {
        Ok(copied) => copied,
        Err(problem)
            if how == How::Clone
                && problem.downcast_ref::<rustix::io::Errno>().is_some_and(|one| crate::volume::cannot_clone(*one)) =>
        {
            return Ok(Err(
                "this volume cannot share blocks between files (it can be copied with --or-copy)".to_owned()
            ));
        }
        Err(problem) => return Err(problem),
    };
    if tree::look(&source)? != before {
        crate::scratch::remove_all(&target)?;
        return Ok(Err("somebody was writing into it while it was cloned".to_owned()));
    }
    Ok(Ok(copied))
}

fn os(text: &str) -> &std::ffi::OsStr {
    text.as_ref()
}

fn decides(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let in_cargo = path.parent().is_some_and(|parent| parent.ends_with(".cargo"));
    DECIDERS.contains(&&*name) || in_cargo && ["config", "config.toml"].contains(&&*name)
}

/// Whether what decides the contents of a folder is the same in both places: the names of the files that do, or the
/// first difference.
fn deciders(from: &Git, to: &Git, folder: &Path, more: &[PathBuf]) -> anyhow::Result<Result<BTreeSet<String>, String>> {
    // In the new one, everything is as its index says. That has also what a sparse worktree leaves out.
    let list = to.ask(["ls-files", "--stage", "-z"])?;
    let mut theirs = BTreeMap::new();
    for entry in fields(&list.out) {
        // Mode, name of the object, stage, and after a tab the path.
        let Some(tab) = entry.iter().position(|byte| *byte == b'\t') else { continue };
        let file = path(&entry[tab + 1..]);
        if decides(file) || more.iter().any(|one| one == file) {
            let object = String::from_utf8_lossy(&entry[..tab]).split(' ').nth(1).unwrap_or_default().to_owned();
            theirs.insert(file.to_owned(), object);
        }
    }
    // In the old one, what counts is what is there now, in Git or not.
    let list = from.ask(["ls-files", "--cached", "--others", "--exclude-standard", "-z"])?;
    let mut ours: BTreeSet<PathBuf> =
        fields(&list.out).map(path).filter(|file| decides(file)).map(Path::to_owned).collect();
    ours.extend(more.iter().cloned());
    // Next to the folder, or at the root, there may be some that Git ignores.
    for place in [Path::new(""), folder.parent().unwrap_or(Path::new(""))] {
        ours.extend(DECIDERS.iter().map(|name| place.join(name)));
        ours.extend(["config", "config.toml"].map(|name| place.join(".cargo").join(name)));
    }
    ours.retain(|file| from.folder().join(file).is_file());
    if let Some(missing) = more.iter().find(|file| !ours.contains(*file)) {
        return Ok(Err(format!("{} is not there to be compared", missing.display())));
    }

    let ours: Vec<_> = ours.into_iter().collect();
    for some in ours.chunks(500) {
        let hash = ["hash-object", "--"].map(os);
        let hashes = from.ask(hash.into_iter().chain(some.iter().map(|file| file.as_os_str())))?.text();
        for (file, object) in some.iter().zip(hashes.lines()) {
            match theirs.remove(file) {
                Some(their) if their == object => {}
                Some(_) => return Ok(Err(format!("{} is not the same in both", file.display()))),
                None => return Ok(Err(format!("{} is not in the new worktree", file.display()))),
            }
        }
    }
    if let Some((file, _)) = theirs.first_key_value() {
        return Ok(Err(format!("{} is only in the new worktree", file.display())));
    }
    let name = |file: &PathBuf| file.file_name().map(|name| name.to_string_lossy().into_owned());
    let names: BTreeSet<_> = ours.iter().filter_map(name).collect();
    if !LOCKS.iter().any(|lock| names.contains(*lock)) && more.is_empty() {
        return Ok(Err("no lock file says with what it was made (name one with --same)".to_owned()));
    }
    if around(from.folder()) != around(to.folder()) {
        return Ok(Err("the folders above the two have other configuration".to_owned()));
    }
    Ok(Ok(names))
}

/// The configuration that the folders above a worktree give it, the nearest first.
fn around(top: &Path) -> Vec<(&'static str, Vec<u8>)> {
    const FILES: &[&str] = &[
        ".cargo/config.toml",
        ".cargo/config",
        "rust-toolchain.toml",
        "rust-toolchain",
        ".npmrc",
        ".nvmrc",
        ".tool-versions",
    ];
    let above = top.ancestors().skip(1);
    above
        .flat_map(|folder| FILES.iter().filter_map(|name| Some((*name, std::fs::read(folder.join(name)).ok()?))))
        .collect()
}

/// How long a program may take to say its version.
const PATIENCE: Duration = Duration::from_secs(30);

/// Whether the programs that made the folder are the same in both places.
fn same_tools(from: &Path, to: &Path, folder: &Path, names: &BTreeSet<String>) -> anyhow::Result<Result<(), String>> {
    let tools: [(&[&str], &str, &str); 4] = [
        (&["Cargo.toml", "Cargo.lock"], "rustc", "-vV"),
        (&["package.json"], "node", "--version"),
        (&["go.mod"], "go", "version"),
        (&["Package.swift"], "swift", "--version"),
    ];
    for (files, program, argument) in tools {
        if !files.iter().any(|file| names.contains(*file)) {
            continue;
        }
        let version = |place: &Path| {
            let mut command = Command::new(program);
            // It is asked for its version, and is not to bring another one from the network.
            command.arg(argument).current_dir(place).env("RUSTUP_AUTO_INSTALL", "0").env("GOTOOLCHAIN", "local");
            crate::run::run(&mut command, PATIENCE)
                .ok()
                .filter(|ended| ended.status.success())
                .map(|ended| ended.text())
        };
        let (one, other) = (version(from), version(to));
        if one != other {
            return Ok(Err(format!("{program} is not the same in both")));
        }
        if program == "rustc"
            && let Some(version) = one
            && let Ok(built) = std::fs::read(folder.join(".rustc_info.json"))
            && !built_with(&built, &version)
        {
            return Ok(Err("it was built with another rustc".to_owned()));
        }
    }
    Ok(Ok(()))
}

/// Whether Cargo wrote down this version as one that it used here.
fn built_with(info: &[u8], version: &str) -> bool {
    let info: serde_json::Value = serde_json::from_slice(info).unwrap_or_default();
    let outputs = info["outputs"].as_object();
    outputs
        .is_some_and(|all| all.values().any(|one| one["stdout"].as_str().is_some_and(|out| out.trim_end() == version)))
}

/// A worktree of a repository.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Worktree {
    /// Where it is.
    pub path: PathBuf,
    /// Whether it is the one that has the repository inside.
    pub main: bool,
    /// Its commit.
    pub commit: Option<String>,
    /// Its branch, if it is on one.
    pub branch: Option<String>,
    /// Why somebody locked it. It can be nothing.
    pub locked: Option<String>,
    /// Whether its folder is gone.
    pub gone: bool,
    /// How many files are not committed. Unknown if its folder is gone, or it has none.
    pub not_committed: Option<usize>,
}

/// All the worktrees of a repository, the main one first.
pub fn list(repository: &Path) -> anyhow::Result<Vec<Worktree>> {
    let git = Git::at(repository);
    let mut all = known(repository)?;
    for one in &mut all {
        if !one.gone && one.commit.is_some() {
            one.not_committed = changes(&git.there(&one.path)).ok().map(|changes| changes.len());
        }
    }
    Ok(all)
}

/// The same without looking into them: nobody knows how many files are not committed.
pub(crate) fn known(repository: &Path) -> anyhow::Result<Vec<Worktree>> {
    Ok(parse(&Git::at(repository).ask(["worktree", "list", "--porcelain", "-z"])?.out))
}

fn parse(bytes: &[u8]) -> Vec<Worktree> {
    let mut all: Vec<Worktree> = Vec::new();
    for field in fields(bytes) {
        let (name, value) = match field.iter().position(|byte| *byte == b' ') {
            Some(space) => (&field[..space], &field[space + 1..]),
            None => (field, &[][..]),
        };
        if name == b"worktree" {
            all.push(Worktree { path: path(value).to_owned(), main: all.is_empty(), ..Worktree::default() });
            continue;
        }
        let Some(one) = all.last_mut() else { continue };
        let value = String::from_utf8_lossy(value).into_owned();
        match name {
            b"HEAD" => one.commit = Some(value),
            b"branch" => one.branch = Some(value.strip_prefix("refs/heads/").unwrap_or(&value).to_owned()),
            b"locked" => one.locked = Some(value),
            b"prunable" => one.gone = true,
            _ => {}
        }
    }
    all
}

/// The files that are not committed, whatever the configuration of whoever asks says of showing them.
fn changes(git: &Git) -> anyhow::Result<Vec<String>> {
    let status = ["--no-optional-locks", "status", "--porcelain=v1", "-z", "--untracked-files=all", "--no-renames"];
    let list = git.ask(status.into_iter().chain(["--ignore-submodules=none"]))?;
    Ok(fields(&list.out)
        .map(|field| String::from_utf8_lossy(field.get(3..).unwrap_or_default()).into_owned())
        .collect())
}

/// How it went with a worktree that was to go.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Removed {
    /// Which one.
    pub path: PathBuf,
    /// Whether it is gone.
    pub removed: bool,
    /// Why it is not.
    pub why_not: Option<String>,
    /// Up to ten of the files that are not committed.
    pub not_committed: Vec<String>,
    /// Files that Git ignores and that went with it, other than whole folders. Up to ten.
    pub ignored: Vec<String>,
}

/// Removes a worktree, unless there is work in it that is nowhere else.
pub fn remove(folder: &Path) -> anyhow::Result<Removed> {
    let git = Git::at(folder);
    let top = PathBuf::from(git.ask(["rev-parse", "--show-toplevel"])?.text());
    let git = git.there(&top);
    let mut answer =
        Removed { path: top.clone(), removed: false, why_not: None, not_committed: Vec::new(), ignored: Vec::new() };
    let no = |mut answer: Removed, why: &str| {
        answer.why_not = Some(why.to_owned());
        Ok(answer)
    };
    let all = parse(&git.ask(["worktree", "list", "--porcelain", "-z"])?.out);
    let Some(this) = all.iter().find(|one| one.path == top) else {
        anyhow::bail!("Git does not have {} among its worktrees", top.display());
    };
    if this.main {
        return no(answer, "it is the main worktree, that has the repository inside");
    }
    if let Some(why) = &this.locked {
        return no(answer, &format!("somebody locked it: {why}"));
    }
    let mut changes = changes(&git)?;
    if !changes.is_empty() {
        let many = changes.len();
        changes.truncate(10);
        answer.not_committed = changes;
        return no(answer, &format!("{many} files are not committed"));
    }
    // Git does not look at these, so nobody knows whether they have work inside. Capital letters are those that it does.
    let list = git.ask(["ls-files", "-v", "-z"])?;
    if fields(&list.out).any(|field| field.first().is_some_and(u8::is_ascii_lowercase)) {
        return no(answer, "Git was told not to look at some of its files (assume-unchanged)");
    }
    for step in
        ["MERGE_HEAD", "REBASE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD", "rebase-merge", "rebase-apply", "BISECT_LOG"]
    {
        let place = PathBuf::from(git.ask(["rev-parse", "--git-path", step])?.text());
        if top.join(place).exists() {
            return no(answer, "a merge, a rebase or something like it is halfway");
        }
    }
    if this.branch.is_none()
        && let Some(commit) = &this.commit
        && git.ask(["for-each-ref", "--count=1", "--contains", commit])?.out.is_empty()
    {
        return no(answer, "it has commits that are on no branch");
    }
    let list = git.ask(["ls-files", "--others", "--ignored", "--exclude-standard", "--directory", "-z"])?;
    let ignored = fields(&list.out).filter(|name| !name.ends_with(b"/")).take(10);
    answer.ignored = ignored.map(|name| String::from_utf8_lossy(name).into_owned()).collect();
    let main = git.there(&all[0].path);
    // Without --force, so that Git looks once more at what may have changed since we did.
    let ended = main.try_ask([os("worktree"), os("remove"), os("--"), top.as_os_str()])?;
    if !ended.status.success() {
        return no(answer, ended.err.trim());
    }
    answer.removed = true;
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_of_git_is_read() {
        let text = b"worktree /a/main\0HEAD 11\0branch refs/heads/main\0\0worktree /a/with space\nand line\0HEAD 22\0detached\0locked for a reason\0\0worktree /a/gone\0HEAD 33\0branch refs/heads/x/y\0prunable gitdir file points to non-existent location\0\0";
        let all = parse(text);
        assert_eq!(all.len(), 3);
        assert!(all[0].main && !all[1].main);
        assert_eq!(all[1].path, Path::new("/a/with space\nand line"));
        assert_eq!((all[1].branch.as_deref(), all[1].locked.as_deref()), (None, Some("for a reason")));
        assert_eq!((all[2].branch.as_deref(), all[2].gone), (Some("x/y"), true));
        assert!(parse(b"\0\0rubbish\0").is_empty());
    }

    #[test]
    fn what_decides_a_build_is_known() {
        for file in ["Cargo.lock", "a/b/package.json", ".cargo/config.toml", "x/.cargo/config"] {
            assert!(decides(Path::new(file)), "{file}");
        }
        for file in ["src/main.rs", "config.toml", "Cargo.lock.old", ".cargo/credentials.toml"] {
            assert!(!decides(Path::new(file)), "{file}");
        }
    }

    #[test]
    fn the_compiler_that_built_it_has_to_be_there() {
        let info = br#"{"rustc_fingerprint":1,"outputs":{"9":{"success":true,"stdout":"rustc 1.0\nhost: x\n"},"8":{"stdout":""}}}"#;
        assert!(built_with(info, "rustc 1.0\nhost: x"));
        assert!(!built_with(info, "rustc 1.1\nhost: x"));
        assert!(!built_with(b"damaged", "rustc 1.0"));
    }
}
