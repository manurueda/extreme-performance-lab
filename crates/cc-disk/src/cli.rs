//! What somebody can ask for.

use crate::compare;
use crate::hook;
use crate::io;
use crate::search;
use crate::space;
use crate::units::{Dice, duration, human, percentile, size};
use crate::worktree::{self, New};
use clap::{Args, Parser, Subcommand};
use lab_core::measure::Measure;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

/// Measures disks, clones and worktrees, and makes worktrees that are ready to work.
#[derive(Debug, Parser)]
#[command(name = "cc-disk", version, propagate_version = true)]
pub struct Cli {
    /// Answer in JSON. What measures always does.
    #[arg(long, global = true)]
    json: bool,
    /// The folder of the lab. Nothing here needs it, and every program takes it.
    #[arg(long, global = true, value_name = "FOLDER")]
    lab: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Measure one thing, and print a line of JSON for each way of doing it. What it writes goes away
    #[command(subcommand)]
    Probe(Probe),
    /// Say how much room some trees really take, when they share blocks
    Space {
        /// The trees
        #[arg(required = true)]
        paths: Vec<PathBuf>,
    },
    /// Worktrees that are ready to work, and that do not go with work inside
    #[command(subcommand)]
    Worktree(Worktree),
}

#[derive(Debug, Subcommand)]
enum Probe {
    /// Reading and writing on the volume of a folder
    Io(IoArgs),
    /// Copying a folder: sharing its blocks, byte by byte, and as worktrees of Git
    Clone(CloneArgs),
    /// Making, filling, asking and removing worktrees, one alone and several at once
    Worktree(WorktreeArgs),
    /// What the programs that index files do when many appear
    Search(SearchArgs),
}

#[derive(Debug, Args)]
struct IoArgs {
    /// A folder on the volume to measure
    path: PathBuf,
    /// How large the file is
    #[arg(long, value_parser = size, default_value = "128m")]
    size: u64,
    /// The sizes of the blocks
    #[arg(long, value_parser = size, value_delimiter = ',', default_value = "4k,64k,1m")]
    blocks: Vec<u64>,
    /// How many threads do it at once
    #[arg(long, value_delimiter = ',', default_value = "1,8")]
    depths: Vec<u32>,
    /// For how long each one is measured in each round
    #[arg(long, value_parser = duration, default_value = "250ms")]
    time: Duration,
    #[command(flatten)]
    common: Common,
}

/// What all probes that repeat have.
#[derive(Debug, Args)]
struct Common {
    /// How many rounds. Each one goes through everything in an order of its own
    #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u32).range(1..=10_000))]
    rounds: u32,
    /// What the orders are drawn from, to draw the same again
    #[arg(long)]
    seed: Option<u64>,
    /// What to call this volume in the measures, such as `internal`
    #[arg(long)]
    name: Option<String>,
}

#[derive(Debug, Args)]
struct CloneArgs {
    /// The folder to copy. It is only read
    path: PathBuf,
    /// Where to put the copies. Without it, next to the folder
    #[arg(long = "in", value_name = "FOLDER")]
    inside: Option<PathBuf>,
    /// A folder for the worktree that has only some. Without any, the one with most files
    #[arg(long)]
    sparse: Vec<String>,
    #[command(flatten)]
    common: Common,
}

#[derive(Debug, Args)]
struct WorktreeArgs {
    /// The repository. It is only read: the worktrees are of another one that shares its objects
    repo: PathBuf,
    /// How many at once
    #[arg(long, value_delimiter = ',', default_value = "1,2,4")]
    at_once: Vec<u32>,
    /// Where to put them. Without it, next to the repository
    #[arg(long = "in", value_name = "FOLDER")]
    inside: Option<PathBuf>,
    #[command(flatten)]
    common: Common,
}

#[derive(Debug, Args)]
struct SearchArgs {
    /// Where to make the files
    path: PathBuf,
    /// How many
    #[arg(long, default_value_t = 2000)]
    files: u32,
    /// How large each one is
    #[arg(long, value_parser = size, default_value = "4k")]
    size: u64,
    /// For how long to look before making them, and again after
    #[arg(long, value_parser = duration, default_value = "15s")]
    watch: Duration,
    /// What to call this volume in the measures
    #[arg(long)]
    name: Option<String>,
}

#[derive(Debug, Subcommand)]
enum Worktree {
    /// Make one
    Add(AddArgs),
    /// Say which ones there are, and how many files are not committed in each
    List {
        /// The repository, or one of its worktrees
        #[arg(default_value = ".")]
        repo: PathBuf,
    },
    /// Remove one, unless there is work in it that is nowhere else
    Remove {
        /// The worktree
        path: PathBuf,
    },
    /// Make and remove those that Claude Code asks for. It is the program of its hooks WorktreeCreate and WorktreeRemove
    Hook(HookArgs),
}

#[derive(Debug, Args)]
struct HookArgs {
    /// Where to put them, from the root of the repository. Without it, next to it, in a folder with its name and
    /// `.worktrees` behind
    #[arg(long = "in", value_name = "FOLDER")]
    inside: Option<PathBuf>,
    #[command(flatten)]
    warm: WarmArgs,
}

#[derive(Debug, Args)]
struct AddArgs {
    /// The repository, or the worktree of it that has the folders to bring
    repo: PathBuf,
    /// Where to make it
    path: PathBuf,
    /// Make this branch for it. Without it, it is on none
    #[arg(long, short)]
    branch: Option<String>,
    /// From this commit
    #[arg(long, value_name = "COMMIT")]
    from: Option<String>,
    /// Only this folder. It can be said several times
    #[arg(long, value_name = "FOLDER")]
    sparse: Vec<String>,
    #[command(flatten)]
    warm: WarmArgs,
}

/// What a new worktree has already.
#[derive(Debug, Args)]
struct WarmArgs {
    /// Bring this ignored folder, such as target or node_modules, if toolchain, lock files and configuration are the
    /// same. It can be said several times
    #[arg(long, value_name = "FOLDER")]
    warm: Vec<PathBuf>,
    /// This file has to be the same too to bring them. It can be said several times
    #[arg(long, value_name = "FILE")]
    same: Vec<PathBuf>,
    /// If the volume cannot share blocks, copy them byte by byte
    #[arg(long)]
    or_copy: bool,
}

/// Does what was asked, and says how the program ends.
pub fn run(cli: Cli) -> anyhow::Result<ExitCode> {
    crate::stop::listen();
    let result = command(cli);
    match result {
        // Whatever failed because somebody stopped us is not a failure.
        Err(problem) if crate::stop::asked() => {
            eprintln!("cc-disk: {problem:#}");
            Ok(ExitCode::from(130))
        }
        other => other,
    }
}

fn command(cli: Cli) -> anyhow::Result<ExitCode> {
    let _ = cli.lab;
    match cli.command {
        Command::Probe(probe) => {
            let (measures, stopped) = measure(probe)?;
            for one in &measures {
                one.print()?;
                eprintln!("{}", brief(one));
            }
            Ok(match stopped {
                true => ExitCode::from(130),
                false => ExitCode::from(u8::from(measures.iter().all(|one| one.metrics.is_empty()))),
            })
        }
        Command::Space { paths } => {
            for line in space::report(&paths)? {
                if cli.json {
                    println!("{}", serde_json::to_string(&line)?);
                } else {
                    println!("{}", say_space(&line));
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Worktree(Worktree::Add(args)) => {
            let new = New {
                branch: args.branch,
                from: args.from,
                sparse: args.sparse,
                warm: args.warm.warm,
                same: args.warm.same,
                or_copy: args.warm.or_copy,
            };
            let made = worktree::add(&args.repo, &args.path, &new)?;
            if cli.json {
                println!("{}", serde_json::to_string(&made)?);
                return Ok(ExitCode::SUCCESS);
            }
            println!("{} in {:.0} ms (Git {:.0} ms)", made.path.display(), made.whole_ms, made.git_ms);
            for warm in &made.warm {
                let folder = warm.folder.display();
                match (&warm.copied, &warm.why_not) {
                    (Some(copied), _) => println!(
                        "  {folder}: {} files shared and {} copied, {}, in {:.0} ms",
                        copied.cloned,
                        copied.copied,
                        human(copied.bytes),
                        warm.took_ms
                    ),
                    (None, why) => println!("  {folder}: not brought: {}", why.as_deref().unwrap_or("unknown")),
                }
            }
            made.notes.iter().for_each(|note| println!("  {note}"));
            Ok(ExitCode::SUCCESS)
        }
        Command::Worktree(Worktree::List { repo }) => {
            for one in worktree::list(&repo)? {
                if cli.json {
                    println!("{}", serde_json::to_string(&one)?);
                    continue;
                }
                let commit = one.commit.as_deref().map_or("no commit", |commit| commit.get(..10).unwrap_or(commit));
                let branch = one.branch.as_deref().unwrap_or("on no branch");
                let state = match (one.gone, one.not_committed) {
                    (true, _) => "its folder is gone".to_owned(),
                    (_, Some(0)) => "nothing to commit".to_owned(),
                    (_, Some(many)) => format!("{many} files not committed"),
                    (_, None) => "unknown".to_owned(),
                };
                let locked = if one.locked.is_some() { ", locked" } else { "" };
                println!("{}  {commit}  {branch}  {state}{locked}", one.path.display());
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Worktree(Worktree::Remove { path }) => {
            let answer = worktree::remove(&path)?;
            if cli.json {
                println!("{}", serde_json::to_string(&answer)?);
            } else if answer.removed {
                println!("{} is gone", answer.path.display());
                if !answer.ignored.is_empty() {
                    println!("  with these, that Git ignored: {}", answer.ignored.join(", "));
                }
            } else {
                println!("{} stays: {}", answer.path.display(), answer.why_not.as_deref().unwrap_or("unknown"));
                answer.not_committed.iter().for_each(|file| println!("  {file}"));
            }
            Ok(ExitCode::from(u8::from(!answer.removed)))
        }
        Command::Worktree(Worktree::Hook(HookArgs { inside, warm: WarmArgs { warm, same, or_copy } })) => {
            let asked = hook::read(std::io::stdin().lock())?;
            let new = New { warm, same, or_copy, ..New::default() };
            match hook::answer(&asked, inside.as_deref(), &new)? {
                hook::Answer::There(path) => println!("{}", path.display()),
                hook::Answer::Gone => {}
                hook::Answer::Stays(why) => {
                    eprintln!("cc-disk: the worktree stays: {why}");
                    return Ok(ExitCode::from(1));
                }
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn seed(said: Option<u64>) -> u64 {
    let seed = said.unwrap_or_else(Dice::any_seed);
    eprintln!("seed {seed}");
    seed
}

fn measure(probe: Probe) -> anyhow::Result<(Vec<Measure>, bool)> {
    match probe {
        Probe::Io(args) => {
            let options = io::Options {
                size: args.size,
                blocks: args.blocks,
                depths: args.depths,
                time: args.time,
                rounds: args.common.rounds,
                seed: seed(args.common.seed),
                name: args.common.name,
            };
            io::probe(&args.path, &options)
        }
        Probe::Clone(args) => {
            let options = compare::Options {
                inside: args.inside,
                rounds: args.common.rounds,
                seed: seed(args.common.seed),
                sparse: args.sparse,
                name: args.common.name,
            };
            compare::probe(&args.path, &options)
        }
        Probe::Worktree(args) => {
            let options = compare::Options {
                inside: args.inside,
                rounds: args.common.rounds,
                seed: seed(args.common.seed),
                sparse: Vec::new(),
                name: args.common.name,
            };
            compare::worktrees(&args.repo, &args.at_once, &options)
        }
        Probe::Search(args) => {
            anyhow::ensure!(args.size <= 1 << 20, "files of more than 1m are not what this is about");
            let options = search::Options { files: args.files, size: args.size, watch: args.watch, name: args.name };
            search::probe(&args.path, &options)
        }
    }
}

/// A measure in a few words.
fn brief(measure: &Measure) -> String {
    let labels: Vec<_> = measure.labels.iter().map(|(name, value)| format!("{name}={value}")).collect();
    let mut text = format!("{} {}", measure.probe, labels.join(" "));
    for (name, series) in &measure.metrics {
        let mut sorted = series.samples.clone();
        sorted.sort_by(f64::total_cmp);
        let Some(middle) = percentile(&sorted, 0.5) else { continue };
        text.push_str(&format!("\n    {name} {}", series.unit.say(middle)));
    }
    for (what, times) in &measure.failures {
        text.push_str(&format!("\n    failed {times}: {what}"));
    }
    for note in &measure.notes {
        text.push_str(&format!("\n    {note}"));
    }
    text
}

fn say_space(line: &space::Line) -> String {
    let name = line.path.as_ref().map_or("together".to_owned(), |path| path.display().to_string());
    let mut text = format!("{name}: {} really, {} as du says", human(line.real_bytes), human(line.du_bytes));
    if let Some(alone) = line.alone_bytes {
        text.push_str(&format!(", {} that the others here have not", human(alone)));
    }
    if let Some(private) = line.private_bytes {
        text.push_str(&format!(", at least {} free if it goes", human(private)));
    }
    if line.unseen_files > 0 {
        text.push_str(&format!(" ({} files could not be looked into)", line.unseen_files));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn the_arguments_are_well_made() {
        Cli::command().debug_assert();
        for wrong in [
            &["cc-disk", "probe", "io"][..],
            &["cc-disk", "probe", "io", ".", "--blocks", "large"],
            &["cc-disk", "space"],
            &["cc-disk", "worktree", "remove"],
        ] {
            assert!(Cli::try_parse_from(wrong).is_err(), "{wrong:?}");
        }
    }
}
