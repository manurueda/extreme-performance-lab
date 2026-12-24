//! `cc-audit`: what Claude Code has installed and configured, where it comes from and what wins. It only reads.

use anyhow::{Context as _, bail};
use cc_audit::backlog::{self, Wanted};
use cc_audit::context::Context;
use cc_audit::{Audit, Places, clean, cost, diff, export, instructions, machine, show, tools};
use clap::{Args, Parser, Subcommand};
use lab_core::lab::Lab;
use lab_core::private::Sealer;
use serde::Serialize;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// What Claude Code has installed and configured, where each thing comes from and which one wins. It only reads.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
    /// Answer in JSON, one object for each line
    #[arg(long, global = true)]
    json: bool,
    /// The folder of the lab. By default the nearest one above with a `lab.toml`
    #[arg(long, global = true, env = "CC_LAB_HOME", value_name = "FOLDER")]
    lab: Option<PathBuf>,
    #[command(flatten)]
    where_: Where,
}

/// Where to look.
#[derive(Args)]
struct Where {
    /// The folder where the sessions would start. By default, this one
    #[arg(long, global = true, value_name = "FOLDER", default_value = ".")]
    project: PathBuf,
    /// Another home to look at, instead of yours
    #[arg(long, global = true, value_name = "FOLDER")]
    home: Option<PathBuf>,
    /// The folder with the settings of an organisation, if it is not that of the system
    #[arg(long, global = true, value_name = "FOLDER")]
    managed: Option<PathBuf>,
    /// What `claude --settings` would be given: a file, or JSON
    #[arg(long, global = true, value_name = "FILE_OR_JSON")]
    settings: Option<String>,
}

#[derive(Subcommand)]
enum Command {
    /// Everything that Claude Code finds: where it comes from, and what wins
    Claude,
    /// What is in front of the model from the start, and what waits until it is needed
    Context,
    /// What is repeated, contradicts itself or names what is not there, with its file and its line
    Instructions,
    /// Which hooks make Claude wait, and which could work behind it
    Hooks {
        /// Events of the lab, to know how often they run and how long they take
        #[arg(long, value_name = "FILE")]
        events: Option<PathBuf>,
    },
    /// The MCP servers, as a table to decide about each one. It starts none
    Mcp {
        /// As Markdown, to write the decisions in it
        #[arg(long, conflicts_with = "json")]
        markdown: bool,
    },
    /// The machine under it: hardware, system, shell, tools, disks, network and what else runs
    Machine,
    /// Writes an inventory that can be verified: JSON, Markdown and fingerprints
    Export {
        /// An empty folder. By default, a new one in the private folder of the lab
        folder: Option<PathBuf>,
    },
    /// Whether the files of an inventory are as they were
    Verify {
        /// The folder of the inventory
        inventory: PathBuf,
    },
    /// What changed between two inventories, and whether the baselines have to be repeated
    Diff {
        /// The first one: its folder, or its JSON
        before: PathBuf,
        /// The second one
        after: PathBuf,
    },
    /// Drafts of experiments from what was found, those that could take off most time first
    Backlog {
        /// Write each one as a TOML file in this folder
        #[arg(long, value_name = "FOLDER")]
        write: Option<PathBuf>,
        /// Events of the lab, to know what the hooks cost
        #[arg(long, value_name = "FILE")]
        events: Option<PathBuf>,
        /// The number of the first one. By default, the next one that the lab does not have
        #[arg(long)]
        first: Option<u32>,
        /// Who answers for them
        #[arg(long, default_value = "unassigned")]
        owner: String,
        /// A task that they run. It can be said several times
        #[arg(long = "task", default_value = "EP-01")]
        tasks: Vec<String>,
        /// The model, if the settings do not say one by its whole name
        #[arg(long, default_value = "claude-opus-5-6")]
        model: String,
        /// The effort, if nobody knows which one there is
        #[arg(long, default_value = "medium")]
        effort: String,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    // What we ask something ends with us.
    let ready = cc_host::guard::install().context("the signals");
    match ready.and_then(|()| run(&cli)) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(problem) => {
            // The message can have the name of a file, and that the name of somebody.
            eprintln!("cc-audit: {}", lab_core::private::scrub(&format!("{problem:#}")));
            ExitCode::from(2)
        }
    }
}

/// Whether the answer is yes.
fn run(cli: &Cli) -> anyhow::Result<bool> {
    match &cli.command {
        Command::Claude => {
            let mut audit = look(cli, None)?;
            // Without a lab there are no records, and the rest is an answer all the same.
            match Lab::find(cli.lab.as_deref()) {
                Ok(lab) => audit.inventory.native_tools = tools::last_seen(&lab.runs()),
                Err(problem) if cli.lab.is_some() => return Err(problem.into()),
                Err(_) => {}
            }
            answer(cli, &audit.inventory, || show::text(&show::inventory(&audit.inventory)))?;
        }
        Command::Context => {
            let context = Context::of(&look(cli, None)?.inventory);
            answer(cli, &context, || show::text(&show::context(&context)))?;
        }
        Command::Instructions => {
            let audit = look(cli, None)?;
            let findings = instructions::findings(&audit, &places(cli)?);
            if cli.json {
                lines(&findings)?;
            } else {
                say(&show::text(&show::findings(&findings)))?;
            }
        }
        Command::Hooks { events } => {
            let hooks = look(cli, None)?.inventory.hooks;
            let cost = events.as_deref().map(|file| costs(file, &hooks)).transpose()?;
            if cli.json {
                lines(&hooks)?;
                lines(cost.as_slice())?;
            } else {
                let mut sections = vec![show::hooks(&hooks)];
                sections.extend(cost.iter().flat_map(show::cost));
                say(&show::text(&sections))?;
            }
        }
        Command::Mcp { markdown } => {
            let servers = look(cli, None)?.inventory.servers;
            let table = [show::servers(&servers)];
            if cli.json {
                lines(&servers)?;
            } else {
                say(&if *markdown { show::to_markdown(&table) } else { show::text(&table) })?;
            }
        }
        Command::Machine => {
            let machine = machine::take(&lab(cli)?)?;
            answer(cli, &machine, || show::text(&show::machine(&machine)))?;
        }
        Command::Export { folder } => {
            let lab = lab(cli)?;
            let mut audit = look(cli, Some(&lab.sealer()?))?;
            audit.inventory.machine = Some(machine::take(&lab)?);
            audit.inventory.native_tools = tools::last_seen(&lab.runs());
            let stamp = audit.inventory.made.strftime("%Y%m%dT%H%M%SZ").to_string();
            let folder = folder.clone().unwrap_or_else(|| lab.private().join("inventories").join(stamp));
            let made = export::write(&folder, &audit.inventory)?;
            let paths: Vec<_> = made.iter().map(|path| path.display().to_string()).collect();
            answer(cli, &serde_json::json!({ "files": paths }), || paths.join("\n") + "\n")?;
        }
        Command::Verify { inventory } => {
            export::intact(inventory)?;
            let before = export::read(inventory)?;
            let now = look(cli, Some(&lab(cli)?.sealer()?))?.inventory;
            if before.project != now.project {
                bail!("that inventory is of {}: say it with --project", before.project);
            }
            let verified = export::compare_files(&before, &now)?;
            answer(cli, &verified, || show::text(&show::verified(&verified)))?;
            return Ok(verified.holds());
        }
        Command::Diff { before, after } => {
            let diff = diff::diff(&export::read(before)?, &export::read(after)?);
            answer(cli, &diff, || show::text(&show::diff(&diff)))?;
            return Ok(diff.changes.is_empty());
        }
        Command::Backlog { write, events, first, owner, tasks, model, effort } => {
            let audit = look(cli, None)?;
            let findings = instructions::findings(&audit, &places(cli)?);
            let cost = events.as_deref().map(|file| costs(file, &audit.inventory.hooks)).transpose()?;
            let first = match first {
                Some(first) => *first,
                None => backlog::next_number(&lab(cli)?.experiments()),
            };
            let wanted = Wanted {
                first,
                owner: owner.clone(),
                tasks: tasks.iter().map(|task| task.as_str().into()).collect(),
                model: model.clone(),
                effort: effort.clone(),
            };
            let drafts = backlog::backlog(&audit.inventory, &findings, cost.as_ref(), &wanted)?;
            if let Some(folder) = write {
                for draft in &drafts {
                    let file = folder.join(format!("{}.toml", draft.experiment.id));
                    if file.exists() {
                        bail!("{} is there already, and is not replaced", file.display());
                    }
                    lab_core::jsonl::replace(&file, draft.toml()?.as_bytes())?;
                    eprintln!("wrote {}", file.display());
                }
            }
            if cli.json {
                let whole = |draft: &backlog::Draft| -> anyhow::Result<_> {
                    let (id, toml) = (&draft.experiment.id, draft.toml()?);
                    let experiment = &draft.experiment;
                    Ok(serde_json::json!({
                        "id": id, "experiment": experiment, "because": draft.because, "first": draft.first,
                        "tokens": draft.tokens, "toml": toml,
                    }))
                };
                lines(&drafts.iter().map(whole).collect::<anyhow::Result<Vec<_>>>()?)?;
            } else {
                say(&show::text(&show::drafts(&drafts)))?;
            }
        }
    }
    Ok(true)
}

fn places(cli: &Cli) -> anyhow::Result<Places> {
    let environment =
        std::env::vars_os().filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)));
    let mut places = Places::of(&cli.where_.project, cli.where_.home.as_deref(), environment.collect())?;
    if let Some(managed) = &cli.where_.managed {
        places.managed.clone_from(managed);
        places.preferences.clear();
    }
    places.said.clone_from(&cli.where_.settings);
    if let Some(said) = places.said.as_ref().filter(|said| !said.trim_start().starts_with('{'))
        && !Path::new(said).is_file()
    {
        bail!("--settings names a file that is not there");
    }
    Ok(places)
}

fn lab(cli: &Cli) -> anyhow::Result<Lab> {
    Ok(Lab::find(cli.lab.as_deref())?)
}

fn look(cli: &Cli, sealer: Option<&Sealer>) -> anyhow::Result<Audit> {
    let audit = cc_audit::audit(&places(cli)?, sealer)?;
    let fast = &audit.inventory.mind.fast;
    if fast.on {
        eprintln!("cc-audit: FAST MODE IS ON: {}. In this lab it is always off.", fast.why);
    } else if !fast.asked_by.is_empty() {
        eprintln!("cc-audit: somebody asks for fast mode, and it does not count: {}.", fast.why);
    }
    for problem in &audit.inventory.problems {
        eprintln!("cc-audit: {}: {}", problem.file, problem.what);
    }
    Ok(audit)
}

fn costs(file: &Path, hooks: &[cc_audit::hooks::Hook]) -> anyhow::Result<cost::Cost> {
    let (events, broken) = lab_core::jsonl::read_all(file).context("the events")?;
    clean::gate(&cost::cost(&events, broken, hooks))
}

/// One answer, for a program or for a person.
fn answer(cli: &Cli, value: &impl Serialize, text: impl FnOnce() -> String) -> anyhow::Result<()> {
    if cli.json { say(&(serde_json::to_string(value)? + "\n")) } else { say(&text()) }
}

fn lines(all: &[impl Serialize]) -> anyhow::Result<()> {
    let lines = all.iter().map(serde_json::to_string).collect::<Result<Vec<_>, _>>()?;
    say(&lines.iter().map(|line| format!("{line}\n")).collect::<String>())
}

/// Whoever reads can leave before the end, as `head` does.
fn say(text: &str) -> anyhow::Result<()> {
    let mut output = std::io::stdout().lock();
    match output.write_all(text.as_bytes()).and_then(|()| output.flush()) {
        Err(problem) if problem.kind() != std::io::ErrorKind::BrokenPipe => Err(problem).context("standard output"),
        _ => Ok(()),
    }
}
