//! The commands of `cc-resources`.

use crate::client::{self, Ask, INSIDE, RUN, Start, TURNS};
use crate::execute;
use crate::server::{Server, Settings};
use crate::services::{self, Spec};
use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use lab_core::lab::Lab;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Duration;

/// Turns for builds and tests, one jobserver for all of them, and services that are shared.
#[derive(Debug, Parser)]
#[command(name = "cc-resources", version)]
struct Cli {
    /// The folder of the lab. Without it, the one in `CC_LAB_HOME`, or the nearest one above with a `lab.toml`. If
    /// `CC_RESOURCES_LAB` has another one, that one gives the turns.
    #[arg(long, global = true, value_name = "FOLDER")]
    lab: Option<PathBuf>,
    /// Answer in JSON, one object for each line.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Action,
}

#[derive(Debug, Subcommand)]
enum Action {
    /// Give the turns. `run` starts one by itself when there is none.
    Serve(Serve),
    /// End the server, if nobody has a turn.
    Stop,
    /// Run a command when it is its turn. It ends as the command ends.
    Run(Run),
    /// Run a command, keep all that it says in a file, and print only what matters. It ends as the command ends.
    Digest(Digest),
    /// Which packages the work of this folder can break, and how to test them.
    Affected {
        /// Against where this work left this branch.
        #[arg(long, default_value = "origin/main")]
        base: String,
        /// Everything, as before putting it together.
        #[arg(long, conflicts_with = "base")]
        all: bool,
    },
    /// Services that several share, from `services.toml` of the lab.
    #[command(subcommand)]
    Services(Services),
    /// Who has a turn, who waits and why. It ends with 1 if there is no server.
    Status {
        /// In the format of Prometheus.
        #[arg(long, conflicts_with = "json")]
        prometheus: bool,
    },
    /// Questions that take a while. The answer is a measure for each thing, in JSON.
    #[command(subcommand)]
    Probe(Probe),
}

#[derive(Debug, Args)]
struct Serve {
    /// How many processors to give. Without it, all.
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=4096))]
    cpus: Option<u32>,
    /// Memory that always stays free. Without it, a tenth.
    #[arg(long, value_name = "SIZE", value_parser = bytes)]
    leave_memory: Option<u64>,
    /// Space on the disk that always stays free.
    #[arg(long, value_name = "SIZE", default_value = "5G", value_parser = bytes)]
    leave_disk: u64,
    /// While somebody has a turn, nobody else begins if this share of the last seconds was waiting for the disk, from 0 to
    /// 1. `off` does not look at it.
    #[arg(long, value_name = "SHARE", default_value = "0.8", value_parser = share)]
    disk_waiting: Share,
    /// End after this many seconds without anybody.
    #[arg(long, value_name = "SECONDS")]
    idle_exit_s: Option<u64>,
    /// Leave it running, and come back when it listens.
    #[arg(long)]
    background: bool,
}

/// A share of something, or that nobody looks at it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Share(Option<f64>);

fn share(text: &str) -> Result<Share, String> {
    if text == "off" {
        return Ok(Share(None));
    }
    let share = text.parse().ok().filter(|share| (0.0..=1.0).contains(share));
    share.map(|share| Share(Some(share))).ok_or_else(|| "it is a number from 0 to 1, or off".to_owned())
}

#[derive(Debug, Args)]
struct Run {
    /// How many processors it keeps busy for sure. Cargo asks the jobserver for more, so 1 is right for a build. For
    /// tests, say as many as run at once.
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=4096))]
    cpus: u32,
    /// How much memory it may need, such as `6G`.
    #[arg(long, value_name = "SIZE", default_value = "2G", value_parser = bytes)]
    memory: u64,
    /// What it is, for people. Without it, the beginning of the command.
    #[arg(long)]
    label: Option<String>,
    /// Do not run it without a turn. Otherwise, without a server that works, it runs all the same and says so.
    #[arg(long)]
    require: bool,
    /// Give up after this many seconds of waiting.
    #[arg(long, value_name = "SECONDS")]
    patience_s: Option<u64>,
    /// The command, after `--`.
    #[arg(last = true, required = true)]
    command: Vec<String>,
}

#[derive(Debug, Args)]
struct Digest {
    /// Where to keep all that it says. Without it, a new file in `data/logs` of the lab.
    #[arg(long, value_name = "FILE")]
    log: Option<PathBuf>,
    /// How many lines of failures to print at most.
    #[arg(long, default_value_t = 40)]
    lines: usize,
    /// Do not ask Cargo for its messages in JSON.
    #[arg(long)]
    as_it_is: bool,
    /// The command, after `--`.
    #[arg(last = true, required = true)]
    command: Vec<String>,
}

#[derive(Debug, Subcommand)]
enum Services {
    /// Those that there are, and how they are.
    List,
    /// Run a command while these services are there. It ends as the command ends.
    With {
        /// Their names in `services.toml`.
        #[arg(required = true)]
        names: Vec<String>,
        /// The command, after `--`.
        #[arg(last = true, required = true)]
        command: Vec<String>,
    },
}

#[derive(Debug, Subcommand)]
enum Probe {
    /// The same commands at once, with the queue and without it.
    Contention(crate::contention::Options),
    /// Builds and agents, alone and at once, and what the compilers and the linkers did.
    Beside(crate::beside::Options),
}

/// A size such as `512M`, `6G` or `1048576`.
pub(crate) fn bytes(text: &str) -> Result<u64, String> {
    let wrong = || format!("`{text}` is not a size such as 512M or 6G");
    let plain = text.trim().trim_end_matches(['b', 'B']).trim_end_matches(['i', 'I']);
    let (number, times) = match plain.char_indices().last() {
        Some((at, 'k' | 'K')) => (&plain[..at], 1_u64 << 10),
        Some((at, 'm' | 'M')) => (&plain[..at], 1 << 20),
        Some((at, 'g' | 'G')) => (&plain[..at], 1 << 30),
        Some((at, 't' | 'T')) => (&plain[..at], 1 << 40),
        _ => (plain, 1),
    };
    let number: f64 = number.trim().parse().map_err(|_| wrong())?;
    let all = number * times as f64;
    // More than this nobody has, and a number that is not one is not a size either.
    if (0.0..=1e18).contains(&all) { Ok(all as u64) } else { Err(wrong()) }
}

/// Does what the arguments say. `run`, `digest` and `services with` end as their command does. The others with 0 if they
/// did it, 1 if they did and the answer is no, and 2 if they could not.
pub fn main() -> ExitCode {
    if let Some(code) = crate::stopwatch::instead() {
        return code;
    }
    let cli = Cli::parse();
    match cc_host::guard::install().context("the signals").and_then(|()| run(cli)) {
        Ok(code) => code,
        Err(problem) if closed(&problem) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("cc-resources: {problem:#}");
            ExitCode::from(2)
        }
    }
}

/// Whether it is only that whoever was reading has enough.
fn closed(problem: &anyhow::Error) -> bool {
    problem.downcast_ref::<io::Error>().is_some_and(|problem| problem.kind() == io::ErrorKind::BrokenPipe)
}

fn run(cli: Cli) -> Result<ExitCode> {
    let lab = Lab::find(cli.lab.as_deref())?;
    // The server and what it starts run in other folders.
    let lab = Lab::open(std::path::absolute(lab.root())?)?;
    let turns = match std::env::var_os(TURNS).filter(|root| cli.lab.is_none() && !root.is_empty()) {
        Some(root) => Lab::open(root)?,
        None => lab.clone(),
    };
    let answer = |yes: bool| if yes { ExitCode::SUCCESS } else { ExitCode::from(1) };
    match cli.command {
        Action::Serve(options) => serve(&turns, options),
        Action::Stop => {
            let there = client::stop(&turns)?;
            eprintln!("{}", if there { "it has ended" } else { "there was none" });
            Ok(ExitCode::SUCCESS)
        }
        Action::Run(options) => queued(&turns, options),
        Action::Digest(options) => digest(&lab, options, cli.json),
        Action::Affected { base, all } => {
            let found = crate::affected::affected(&std::env::current_dir()?, &base, all)?;
            let mut out = io::stdout().lock();
            if cli.json {
                writeln!(out, "{}", serde_json::to_string(&found)?)?;
            } else {
                if let Some(because) = &found.because {
                    eprintln!("everything, because of {because}");
                } else if found.packages.is_empty() {
                    eprintln!("nothing that a test could see");
                }
                for command in &found.commands {
                    writeln!(out, "{}", command.join(" "))?;
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Action::Services(Services::List) => list(&lab, &turns, cli.json),
        Action::Services(Services::With { names, command }) => with(&lab, &turns, &names, &command),
        Action::Status { prometheus } => {
            let Some(status) = client::status(&turns)? else {
                eprintln!("no server is running");
                return Ok(ExitCode::from(1));
            };
            let mut out = io::stdout().lock();
            if cli.json {
                writeln!(out, "{}", serde_json::to_string(&status)?)?;
            } else if prometheus {
                write!(out, "{}", status.prometheus())?;
            } else {
                write!(out, "{}", status.text())?;
            }
            Ok(ExitCode::SUCCESS)
        }
        Action::Probe(Probe::Contention(options)) => crate::contention::run(&options, &lab).map(answer),
        Action::Probe(Probe::Beside(options)) => crate::beside::run(&options, &lab).map(answer),
    }
}

fn serve(lab: &Lab, options: Serve) -> Result<ExitCode> {
    if options.background {
        let mut arguments = vec!["--leave-disk".to_owned(), options.leave_disk.to_string()];
        let share = options.disk_waiting.0.map_or_else(|| "off".to_owned(), |share| share.to_string());
        arguments.extend(["--disk-waiting".to_owned(), share]);
        let mut add = |name: &str, value: Option<String>| {
            arguments.extend(value.into_iter().flat_map(|value| [name.to_owned(), value]));
        };
        add("--cpus", options.cpus.map(|cpus| cpus.to_string()));
        add("--leave-memory", options.leave_memory.map(|bytes| bytes.to_string()));
        add("--idle-exit-s", options.idle_exit_s.map(|seconds| seconds.to_string()));
        client::start_behind(lab, &std::env::current_exe()?, &arguments)?;
        return Ok(ExitCode::SUCCESS);
    }
    let mut settings = Settings::of(lab);
    settings.cpus = options.cpus.unwrap_or(settings.cpus);
    settings.memory_reserve = options.leave_memory.unwrap_or(settings.memory_reserve);
    settings.disk_reserve = options.leave_disk;
    settings.disk_limit = options.disk_waiting.0;
    settings.idle_exit = options.idle_exit_s.map(Duration::from_secs);
    let socket = crate::folder::socket(&settings.folder);
    let Some(server) = Server::bind(settings)? else {
        // Two that came at once: one is enough, and that is not a mistake.
        eprintln!("another one is running already");
        return Ok(ExitCode::SUCCESS);
    };
    eprintln!("giving turns at {}", socket.display());
    server.run()?;
    Ok(ExitCode::SUCCESS)
}

/// The beginning of a command, for people.
fn label(command: &[String]) -> String {
    let program = Path::new(&command[0]).file_name().map_or(command[0].clone(), |name| name.to_string_lossy().into());
    // What comes later can be a text or a secret.
    let rest = command[1..].iter().take(4).take_while(|word| word.len() < 40 && *word != "--" && !word.contains('='));
    std::iter::once(&program).chain(rest).map(String::as_str).collect::<Vec<_>>().join(" ")
}

fn queued(lab: &Lab, options: Run) -> Result<ExitCode> {
    let mut command = Command::new(&options.command[0]);
    command.args(&options.command[1..]);
    let whole = || options.command[0].clone();
    if std::env::var_os(INSIDE).is_some() {
        // Somebody above has a turn and waits for us. If we waited for another one, nobody would ever end.
        return Ok(execute::run(&mut command, |_| ()).with_context(whole)?.follow());
    }
    let ask = Ask {
        cpus: options.cpus,
        memory_bytes: options.memory,
        label: options.label.unwrap_or_else(|| label(&options.command)),
        run: std::env::var(RUN).ok(),
        patience: options.patience_s.map(Duration::from_secs),
    };
    let person = io::stderr().is_terminal();
    let mut told = false;
    let turn = client::lease(lab, &ask, &Start::find(), |ahead, why| {
        // Once is enough for a log. A person sees each reason.
        if person || !told {
            eprintln!("cc-resources: waiting, {ahead} before: {why}");
        }
        told = true;
    });
    let mut turn = match turn {
        Ok(turn) => turn,
        Err(problem) if options.require || options.patience_s.is_some() => return Err(problem.context("no turn")),
        Err(problem) => {
            eprintln!("cc-resources: it runs without a turn: {problem:#}");
            return Ok(execute::run(&mut command, |_| ()).with_context(whole)?.follow());
        }
    };
    turn.prepare(&mut command);
    let ended = execute::run(&mut command, |child| turn.started(child.id())).with_context(whole)?;
    turn.finish(ended.code);
    Ok(ended.follow())
}

fn digest(lab: &Lab, options: Digest, json: bool) -> Result<ExitCode> {
    let log = options.log.unwrap_or_else(|| lab.data().join("logs").join(format!("{}.log", lab_core::RunId::fresh())));
    let words = if options.as_it_is { options.command } else { crate::digest::ask_for_json(&options.command) };
    let mut command = Command::new(&words[0]);
    command.args(&words[1..]);
    let (digest, ended) = crate::digest::run(&mut command, &log)?;
    let text = if json { serde_json::to_string(&digest)? + "\n" } else { digest.text(options.lines) };
    // If nobody reads it, how the command ended is still said.
    let _ = io::stdout().lock().write_all(text.as_bytes());
    Ok(ended.follow())
}

fn list(lab: &Lab, turns: &Lab, json: bool) -> Result<ExitCode> {
    let known = services::known(lab)?;
    let running = client::status(turns)?.map(|status| status.services).unwrap_or_default();
    let mut out = io::stdout().lock();
    let names: std::collections::BTreeSet<_> = known.keys().chain(running.iter().map(|one| &one.name)).collect();
    for name in names {
        let now = running.iter().find(|one| one.name == *name);
        let (state, users, restarts) = now.map_or(("off", 0, 0), |one| (one.state.as_str(), one.users, one.restarts));
        if json {
            let pid = now.and_then(|one| one.pid);
            let one =
                serde_json::json!({ "name": name, "state": state, "pid": pid, "users": users, "restarts": restarts });
            writeln!(out, "{one}")?;
        } else {
            writeln!(out, "{name:<20} {state:<10} {users} use it")?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn with(lab: &Lab, turns: &Lab, names: &[String], command: &[String]) -> Result<ExitCode> {
    let known = services::known(lab)?;
    let start = Start::find();
    let spec = |name: &String| -> Result<Spec> {
        let Some(spec) = known.get(name) else {
            bail!("no service `{name}` in {}", lab.root().join("services.toml").display())
        };
        // Whoever comes from another folder means the same service.
        let folder = spec.folder.as_ref().map_or(lab.root().to_owned(), |folder| lab.root().join(folder));
        Ok(Spec { folder: Some(folder), ..spec.clone() })
    };
    let held = names
        .iter()
        .map(|name| client::hold(turns, name, &spec(name)?, &start).with_context(|| name.clone()))
        .collect::<Result<Vec<_>>>()?;
    let mut run = Command::new(&command[0]);
    run.args(&command[1..]);
    let ended = execute::run(&mut run, |_| ()).with_context(|| command[0].clone())?;
    drop(held);
    Ok(ended.follow())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_as_people_write_them() {
        for (text, size) in [("5", 5), ("2k", 2048), ("1.5G", 3 << 29), ("6GiB", 6 << 30), ("512MB", 512 << 20)] {
            assert_eq!(bytes(text), Ok(size), "{text}");
        }
        for text in ["", "G", "-1", "x5", "nan", "1e40", "ñ"] {
            assert!(bytes(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_share_or_nothing() {
        assert_eq!((share("0.5"), share("off")), (Ok(Share(Some(0.5))), Ok(Share(None))));
        assert!(["", "1.1", "-1", "nan", "80%"].iter().all(|text| share(text).is_err()));
    }

    #[test]
    fn a_label_does_not_tell_too_much() {
        let words = |text: &str| text.split(' ').map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(label(&words("/usr/bin/cargo test -p x")), "cargo test -p x");
        assert_eq!(label(&words("env KEY=secret x")), "env");
        assert_eq!(label(&words("sh")), "sh");
    }
}
