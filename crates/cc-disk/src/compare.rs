//! Clones, copies and worktrees of the same folder against each other: how long, and how much room.

use crate::git::Git;
use crate::scratch::Scratch;
use crate::space;
use crate::stop;
use crate::tree::{self, How};
use crate::units::{Dice, ms};
use crate::volume::{Volume, can_clone};
use anyhow::Context as _;
use lab_core::measure::{Measure, Unit};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// What to measure.
#[derive(Debug, Clone)]
pub struct Options {
    /// Where to put the copies. Nothing: next to the folder.
    pub inside: Option<PathBuf>,
    /// How many times each.
    pub rounds: u32,
    /// What the order of each round is drawn from.
    pub seed: u64,
    /// The folders of the worktree that has only some. Nothing: the one with most files.
    pub sparse: Vec<String>,
    /// What to call the volume.
    pub name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Clone,
    Copy,
    Worktree,
    Sparse,
}

impl Way {
    fn as_str(self) -> &'static str {
        match self {
            Self::Clone => "clone",
            Self::Copy => "copy",
            Self::Worktree => "worktree",
            Self::Sparse => "worktree_sparse",
        }
    }
}

/// Where copies go if nobody says: next to the folder, which is the same volume nearly always.
fn beside(folder: &Path) -> anyhow::Result<PathBuf> {
    let whole = std::fs::canonicalize(folder).with_context(|| format!("finding {}", folder.display()))?;
    Ok(whole.parent().context("there is nothing around the root of a disk")?.to_owned())
}

/// Makes the same folder in each way, and says whether somebody stopped it. The folder and its repository stay as they
/// are.
pub fn probe(folder: &Path, options: &Options) -> anyhow::Result<(Vec<Measure>, bool)> {
    let folder = std::fs::canonicalize(folder).with_context(|| format!("finding {}", folder.display()))?;
    let look = tree::look(&folder)?;
    let inside = options.inside.clone().map_or_else(|| beside(&folder), Ok)?;
    let volume = Volume::of(&inside)?;
    // At most one is there at a time, with a repository to make worktrees from.
    volume.check_room(look.room * 2)?;
    let inside = std::fs::canonicalize(&inside)?;
    anyhow::ensure!(!inside.starts_with(&folder), "the copies cannot go inside of what is copied");
    let scratch = Scratch::new(&inside, true)?;

    let mut ways = vec![Way::Copy];
    if can_clone(scratch.path())? {
        ways.insert(0, Way::Clone);
    } else {
        eprintln!("cc-disk: this volume cannot share blocks, so there is nothing to say of clones");
    }
    let git = Git::at(&folder);
    let mut repository = None;
    let mut sparse = options.sparse.clone();
    if git.is_there() {
        let ours = git.copy_to(&scratch.path().join("repository"))?;
        ways.push(Way::Worktree);
        if sparse.is_empty() {
            sparse.extend(largest_folder(&ours)?);
        }
        if !sparse.is_empty() {
            ways.push(Way::Sparse);
        }
        repository = Some(ours);
    }

    let mut measures: Vec<_> = ways
        .iter()
        .map(|way| volume.measure("disk.clone", options.name.as_deref()).label("way", way.as_str()))
        .collect();
    let mut dice = Dice::new(options.seed);
    let mut order: Vec<usize> = (0..ways.len()).collect();
    for _ in 0..options.rounds {
        dice.shuffle(&mut order);
        for at in &order {
            if stop::asked() {
                break;
            }
            let to = scratch.path().join("made");
            if let Err(problem) = once(ways[*at], &folder, &to, repository.as_ref(), &sparse, &mut measures[*at]) {
                if stop::asked() {
                    break;
                }
                eprintln!("cc-disk: {}: {problem:#}", ways[*at].as_str());
                measures[*at].failed("it could not be made");
                // What is left of it would be in the way of the next one.
                let _ = crate::scratch::remove_all(&to);
                if let Some(repository) = &repository {
                    repository.ask(["worktree", "prune"])?;
                }
            }
        }
    }
    for (way, measure) in ways.iter().zip(&mut measures) {
        if matches!(way, Way::Worktree | Way::Sparse) {
            let note = "only what is in Git; made from a repository of ours, so that yours stays as it is";
            measure.notes.push(note.to_owned());
        }
        if stop::asked() {
            measure.notes.push("somebody stopped it before the end".to_owned());
        }
    }
    Ok((measures, stop::asked()))
}

fn once(
    way: Way,
    from: &Path,
    to: &Path,
    repository: Option<&Git>,
    sparse: &[String],
    measure: &mut Measure,
) -> anyhow::Result<()> {
    let start = Instant::now();
    match (way, repository) {
        (Way::Clone, _) => {
            tree::copy(from, to, How::Clone)?;
        }
        (Way::Copy, _) => {
            tree::copy(from, to, How::Copy)?;
        }
        (Way::Worktree, Some(git)) => add(git, to, &[])?,
        (Way::Sparse, Some(git)) => add(git, to, sparse)?,
        (_, None) => anyhow::bail!("there is no repository"),
    }
    let made = start.elapsed();
    let mut status = None;
    if let (Way::Worktree | Way::Sparse, Some(git)) = (way, repository) {
        status = Some(git.there(to).ask(["status", "--porcelain"])?.took);
    }
    // What is still waiting to be written has no place yet.
    rustix::fs::sync();
    let trees = [space::read(from)?, space::read(to)?];
    let new = space::share(&trees).each[1].alone;
    let start = Instant::now();
    match (way, repository) {
        (Way::Worktree | Way::Sparse, Some(git)) => drop(git.ask(remove(to))?),
        _ => crate::scratch::remove_all(to)?,
    }
    let removed = start.elapsed();
    measure.sample("wall_ms", Unit::Ms, ms(made));
    if let Some(status) = status {
        measure.sample("status_ms", Unit::Ms, ms(status));
    }
    measure.sample("remove_ms", Unit::Ms, ms(removed));
    measure.sample("files", Unit::Count, trees[1].files as f64);
    measure.sample("du_bytes", Unit::Bytes, trees[1].du as f64);
    measure.sample("new_bytes", Unit::Bytes, new as f64);
    Ok(())
}

fn remove(path: &Path) -> [&std::ffi::OsStr; 4] {
    ["worktree".as_ref(), "remove".as_ref(), "--force".as_ref(), path.as_os_str()]
}

/// A worktree of the commit that is there, whole or with only these folders.
fn add(git: &Git, to: &Path, sparse: &[String]) -> anyhow::Result<()> {
    empty(git, to)?;
    if !sparse.is_empty() {
        let set = ["sparse-checkout", "set", "--cone", "--"].map(str::to_owned);
        git.there(to).ask(set.iter().chain(sparse))?;
    }
    git.there(to).ask(["checkout", "--quiet"])?;
    Ok(())
}

/// A worktree without any file yet.
fn empty(git: &Git, to: &Path) -> anyhow::Result<Duration> {
    let add = ["worktree", "add", "--quiet", "--no-checkout", "--detach"].map(std::ffi::OsStr::new);
    Ok(git.ask(add.into_iter().chain([to.as_os_str(), "HEAD".as_ref()]))?.took)
}

/// The folder of the first level with most files in the commit.
fn largest_folder(git: &Git) -> anyhow::Result<Option<String>> {
    let list = git.ask(["ls-tree", "-r", "-z", "--name-only", "HEAD"])?;
    let mut folders = BTreeMap::<String, u64>::new();
    for path in crate::git::fields(&list.out) {
        if let Some((folder, _)) = String::from_utf8_lossy(path).split_once('/') {
            *folders.entry(folder.to_owned()).or_default() += 1;
        }
    }
    Ok(folders.into_iter().max_by_key(|(_, files)| *files).map(|(folder, _)| folder))
}

/// Makes worktrees, one alone and several at once, and measures each step. Nothing is written into the repository.
pub fn worktrees(folder: &Path, at_once: &[u32], options: &Options) -> anyhow::Result<(Vec<Measure>, bool)> {
    let git = Git::at(std::fs::canonicalize(folder).with_context(|| format!("finding {}", folder.display()))?);
    anyhow::ensure!(git.is_there(), "{} is not in a worktree of Git", folder.display());
    let most = at_once.iter().max().copied().unwrap_or(0);
    anyhow::ensure!((1..=64).contains(&most) && !at_once.contains(&0), "from 1 to 64 at once");
    let top = PathBuf::from(git.ask(["rev-parse", "--show-toplevel"])?.text());
    let inside = options.inside.clone().map_or_else(|| beside(&top), Ok)?;
    let volume = Volume::of(&inside)?;
    volume.check_room(checkout_size(&git)? * u64::from(most))?;
    let scratch = Scratch::new(&inside, true)?;
    let ours = git.copy_to(&scratch.path().join("repository"))?;

    let mut measures: Vec<_> = at_once
        .iter()
        .map(|many| volume.measure("disk.worktree", options.name.as_deref()).label("at_once", many.to_string()))
        .collect();
    let mut dice = Dice::new(options.seed);
    let mut order: Vec<usize> = (0..at_once.len()).collect();
    for _ in 0..options.rounds {
        dice.shuffle(&mut order);
        for at in &order {
            if stop::asked() {
                break;
            }
            let start = Instant::now();
            let results: Vec<_> = std::thread::scope(|scope| {
                let one = |number: u32| {
                    let (git, to) = (&ours, scratch.path().join(format!("w{number}")));
                    scope.spawn(move || life(git, &to))
                };
                let threads: Vec<_> = (0..at_once[*at]).map(one).collect();
                threads.into_iter().map(|thread| thread.join()).collect()
            });
            let whole = start.elapsed();
            if stop::asked() {
                break;
            }
            let measure = &mut measures[*at];
            let mut good = true;
            for result in results {
                match result {
                    Ok((steps, None)) => {
                        steps.iter().for_each(|(name, took)| measure.sample(name, Unit::Ms, ms(*took)))
                    }
                    Ok((_, Some(problem))) => {
                        eprintln!("cc-disk: {problem:#}");
                        measure.failed("a step of Git failed");
                        good = false;
                    }
                    Err(_) => anyhow::bail!("measuring a worktree broke"),
                }
            }
            if good {
                measure.sample("whole_ms", Unit::Ms, ms(whole));
            } else {
                for number in 0..at_once[*at] {
                    let _ = crate::scratch::remove_all(&scratch.path().join(format!("w{number}")));
                }
                ours.ask(["worktree", "prune"])?;
            }
        }
    }
    if stop::asked() {
        measures.iter_mut().for_each(|one| one.notes.push("somebody stopped it before the end".to_owned()));
    }
    Ok((measures, stop::asked()))
}

type Steps = Vec<(&'static str, Duration)>;

/// The whole life of a worktree, step by step, and what went wrong if something did.
fn life(git: &Git, to: &Path) -> (Steps, Option<anyhow::Error>) {
    let mut steps = Vec::new();
    let there = git.there(to);
    let mut all = || -> anyhow::Result<()> {
        steps.push(("create_ms", empty(git, to)?));
        steps.push(("checkout_ms", there.ask(["checkout", "--quiet"])?.took));
        steps.push(("status_ms", there.ask(["status", "--porcelain"])?.took));
        steps.push(("remove_ms", git.ask(remove(to))?.took));
        Ok(())
    };
    let problem = all().err();
    (steps, problem)
}

/// How large all the files of the commit are together.
fn checkout_size(git: &Git) -> anyhow::Result<u64> {
    let list = git.ask(["ls-tree", "-r", "-z", "-l", "--full-tree", "HEAD"])?;
    // Mode, kind, name of the object, size, and after a tab the path. A submodule has no size.
    let size = |line: &[u8]| String::from_utf8_lossy(line).split_whitespace().nth(3)?.parse::<u64>().ok();
    Ok(crate::git::fields(&list.out).filter_map(size).map(|size| size.next_multiple_of(4096)).sum())
}
