//! The command line of `cc-bench`.

use crate::check::{self, Looks};
use crate::claude::terminal;
use crate::copy::Places;
use crate::experiments::{self, Loaded};
use crate::plan::{Choice, Plan};
use crate::run::{self, Options, Summary};
use crate::stop::Stop;
use crate::{record, tasks};
use anyhow::{Result, bail};
use clap::{Args, Parser, Subcommand};
use lab_core::experiment::Experiment;
use lab_core::lab::Lab;
use lab_core::run::{Outcome, RunRecord};
use lab_core::say;
use lab_core::task::Task;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

/// Prepares tasks, runs experiments with Claude Code or any program, and checks the work.
#[derive(Debug, Parser)]
#[command(version)]
struct Arguments {
    #[command(flatten)]
    common: Common,
    #[command(subcommand)]
    command: Command,
}

/// What every command takes.
#[derive(Debug, Args)]
struct Common {
    /// The folder of the lab.
    #[arg(long, global = true, value_name = "FOLDER")]
    lab: Option<PathBuf>,
    /// Where the copies of the tasks are made. By default, where the system has what is temporary.
    #[arg(long, global = true, value_name = "FOLDER")]
    work: Option<PathBuf>,
    /// The answer in JSON, one object for each line.
    #[arg(long, global = true)]
    json: bool,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Says whether tasks are good for measuring: the beginning alone fails, and with the reference everything passes.
    Check(CheckArguments),
    /// Says which experiments, suites and tasks there are.
    List,
    /// Says what an experiment would run: in which order, how long and how much at most.
    Plan {
        /// Experiments or suites, by their id or their file.
        #[arg(required = true)]
        experiments: Vec<String>,
        #[command(flatten)]
        choice: Choice,
        /// How much it may cost at most.
        #[arg(long, value_name = "USD", value_parser = money)]
        limit_usd: Option<f64>,
    },
    /// Runs experiments, and writes down each run when it ends.
    Run {
        /// Experiments or suites, by their id or their file.
        #[arg(required = true)]
        experiments: Vec<String>,
        /// Goes on with what is missing, in the same order.
        #[arg(long)]
        resume: bool,
        #[command(flatten)]
        choice: Choice,
        /// Asks the real provider, which somebody pays. Without this, only what costs nothing runs.
        #[arg(long)]
        spend: bool,
        /// Lets Claude Code do anything as you without asking, if an arm says so, with the real provider. A copy of a task
        /// is no sandbox: do it in a container, a virtual machine or a user of its own.
        #[arg(long)]
        without_permissions: bool,
        /// Stops when this much is spent, in all the experiments of this time together.
        #[arg(long, value_name = "USD", value_parser = money)]
        limit_usd: Option<f64>,
        /// Leaves in the folder of each run what Claude Code was told and what it answered, in clear, to look for a
        /// problem. It has prompts and code. Without this it goes when the run ends.
        #[arg(long)]
        keep_conversation: bool,
    },
    /// For the harness: runs Claude Code in a terminal until it delivers.
    #[command(hide = true)]
    InsideTerminal {
        #[arg(long)]
        delivered: PathBuf,
        #[arg(long)]
        screen: PathBuf,
        /// Where a real window listens, to show it there.
        #[arg(long)]
        window: Option<PathBuf>,
        #[arg(last = true, required = true)]
        words: Vec<OsString>,
    },
    /// For Claude Code: a hook that writes down that it has delivered.
    #[command(hide = true)]
    Delivered { file: PathBuf },
    /// For a real window: what runs in it, to show what the others do.
    #[command(hide = true)]
    Inside { job: PathBuf },
}

fn money(text: &str) -> Result<f64, String> {
    let amount = text.parse::<f64>().ok().filter(|amount| amount.is_finite() && *amount > 0.0);
    amount.ok_or_else(|| "it is an amount of dollars, more than nothing".to_owned())
}

#[derive(Debug, Args)]
struct CheckArguments {
    /// Tasks, by their id or their folder. All those of the lab if nobody says.
    tasks: Vec<String>,
    /// Only the beginning, that has to fail.
    #[arg(long, conflicts_with_all = ["reference_only", "read_only"])]
    beginning_only: bool,
    /// Only the reference, that has to pass.
    #[arg(long, conflicts_with = "read_only")]
    reference_only: bool,
    /// Only what can be seen without running anything.
    #[arg(long)]
    read_only: bool,
    /// How many times the reference has to pass, each in a fresh copy.
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=1000))]
    repeat: u32,
    /// Leaves the copies there, and says where.
    #[arg(long)]
    keep: bool,
}

/// Runs the program: 0 if it did what it was asked, 1 if the answer is no, 2 if it could not, 130 after Ctrl-C.
pub fn main() -> ExitCode {
    let arguments = Arguments::parse();
    let stop = match Stop::on_signals() {
        Ok(stop) => stop,
        Err(problem) => {
            eprintln!("cc-bench: {problem}");
            return ExitCode::from(2);
        }
    };
    // These are started by others, and end as those expect.
    match &arguments.command {
        Command::InsideTerminal { delivered, screen, window, words } => {
            return match terminal::drive(words, delivered, screen, window.as_deref(), &stop) {
                Ok(code) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
                Err(problem) => {
                    eprintln!("cc-bench: {problem:#}");
                    ExitCode::from(2)
                }
            };
        }
        Command::Delivered { file } => {
            if let Err(problem) = terminal::delivered(file) {
                eprintln!("cc-bench: {problem:#}");
            }
            // With another end, it would have a say in what Claude Code does.
            return ExitCode::SUCCESS;
        }
        Command::Inside { job } => {
            return match cc_term::inside::run(job) {
                Ok(()) => ExitCode::SUCCESS,
                Err(problem) => {
                    eprintln!("cc-bench: {problem}");
                    ExitCode::FAILURE
                }
            };
        }
        _ => {}
    }
    let done = answer(arguments, &stop);
    if stop.asked() {
        eprintln!("cc-bench: stopped");
        return ExitCode::from(130);
    }
    match done {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(problem) => {
            eprintln!("cc-bench: {problem:#}");
            ExitCode::from(2)
        }
    }
}

fn answer(Arguments { common, command }: Arguments, stop: &Stop) -> Result<bool> {
    let lab = Lab::find(common.lab.as_deref())?;
    match command {
        Command::Check(arguments) => check_tasks(&lab, &common, &arguments, stop),
        Command::List => list(&lab, common.json),
        Command::Plan { experiments, choice, limit_usd } => {
            for loaded in load(&lab, &experiments)? {
                let plan = Plan::of(&loaded, &choice)?;
                if common.json {
                    println!("{}", serde_json::to_string(&plan)?);
                } else {
                    println!("{}", plan.say(true, limit_usd));
                }
            }
            Ok(true)
        }
        Command::Run { experiments, resume, choice, spend, without_permissions, limit_usd, keep_conversation } => {
            let (cut_when, full_when) = (None, None);
            let options = Options {
                resume,
                choice,
                spend,
                without_permissions,
                limit_usd,
                keep_conversation,
                cut_when,
                full_when,
            };
            run_all(&lab, &common, &experiments, options, stop)
        }
        Command::InsideTerminal { .. } | Command::Delivered { .. } | Command::Inside { .. } => {
            bail!("somebody else starts these")
        }
    }
}

/// All of them are read before the first one runs.
fn load(lab: &Lab, said: &[String]) -> Result<Vec<Loaded>> {
    let mut paths = Vec::new();
    for one in said {
        for path in experiments::meant(lab, one)? {
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    paths.iter().map(|path| Loaded::read(lab, path)).collect()
}

fn list(lab: &Lab, json: bool) -> Result<bool> {
    #[derive(serde::Serialize)]
    struct One {
        kind: &'static str,
        id: String,
        title: String,
        /// How many runs of it there are.
        #[serde(skip_serializing_if = "Option::is_none")]
        runs: Option<usize>,
        #[serde(skip_serializing_if = "Option::is_none")]
        problem: Option<String>,
    }
    let mut all = Vec::new();
    for path in experiments::files(lab)? {
        all.push(match lab_core::read_toml::<Experiment>(&path) {
            Ok(experiment) => {
                let problems = experiment.problems();
                One {
                    kind: "experiment",
                    id: experiment.id.to_string(),
                    title: experiment.title,
                    runs: Some(record::of(lab, &experiment.id)?.len()),
                    problem: (!problems.is_empty()).then(|| problems.join("; ")),
                }
            }
            Err(problem) => One {
                kind: "experiment",
                id: path.display().to_string(),
                title: String::new(),
                runs: None,
                problem: Some(problem.to_string()),
            },
        });
    }
    for (_, suite) in experiments::suites(lab)? {
        let title = format!("{} ({})", suite.title, suite.experiments.join(", "));
        all.push(One { kind: "suite", id: suite.id, title, runs: None, problem: None });
    }
    for folder in tasks::folders(lab)? {
        all.push(match Task::read(&folder) {
            Ok(task) => One { kind: "task", id: task.id.to_string(), title: task.title, runs: None, problem: None },
            Err(problem) => One {
                kind: "task",
                id: folder.display().to_string(),
                title: String::new(),
                runs: None,
                problem: Some(problem.to_string()),
            },
        });
    }
    for one in all {
        if json {
            println!("{}", serde_json::to_string(&one)?);
            continue;
        }
        let runs = one.runs.filter(|runs| *runs > 0).map(|runs| format!("  [{runs} runs]")).unwrap_or_default();
        let problem = one.problem.map(|problem| format!("  problem: {problem}")).unwrap_or_default();
        println!("{:<10}  {:<10}  {}{runs}{problem}", one.kind, one.id, one.title);
    }
    Ok(true)
}

fn run_all(lab: &Lab, common: &Common, said: &[String], mut options: Options, stop: &Stop) -> Result<bool> {
    let all = load(lab, said)?;
    // Nobody hears in the middle of a suite that something was missing.
    for loaded in &all {
        let plan = Plan::of(loaded, &options.choice)?;
        run::consent(loaded, &plan, &options).inspect_err(|_| eprint!("{}", plan.say(false, options.limit_usd)))?;
    }
    let places = Places::new(common.work.as_deref(), lab.data().join("git"))?.listed(lab.scratches());
    let mut whole = true;
    for loaded in &all {
        let plan = Plan::of(loaded, &options.choice)?;
        eprint!("{}", plan.say(false, options.limit_usd));
        let mut at = 0;
        let summary = run::run(lab, loaded, &places, &options, stop, |record| {
            at += 1;
            eprintln!("  {at:>4}  {}", line(record, !lab.config.encrypt_to.is_empty()));
        })?;
        if common.json {
            println!("{}", serde_json::to_string(&summary)?);
        } else {
            println!("{}", words(&summary));
        }
        whole &= summary.ended_early.is_none();
        options.limit_usd = options.limit_usd.map(|limit| (limit - summary.spent_usd).max(f64::MIN_POSITIVE));
        if stop.asked() {
            break;
        }
    }
    Ok(whole)
}

/// A run in one line, for whoever watches.
fn line(record: &RunRecord, encrypts: bool) -> String {
    let task = record.task.as_ref().map(|task| format!(" · {task}")).unwrap_or_default();
    let copies = if record.copies > 1 { format!(" · {} at once", record.copies) } else { String::new() };
    let mut text = format!("{}{task}{copies}: {}", record.arm, record.outcome.word());
    let time = record.tvc_ms.or_else(|| record.metrics.get("wall_ms")?.value().copied());
    match &record.outcome {
        Outcome::Accepted => text += &time.map(|ms| format!(" in {:.3} s", ms / 1e3)).unwrap_or_default(),
        Outcome::Rejected { failed } => text += &format!(" ({})", failed.join(", ")),
        Outcome::Failed { why } | Outcome::Stopped { why } => text += &format!(" ({why})"),
        Outcome::TimedOut => {}
    }
    for problem in &record.problems {
        text += &format!("\n        cannot be compared: {problem}");
    }
    if matches!(record.outcome, Outcome::Failed { .. }) && !record.gone.is_empty() {
        let (many, run) = (say::many(record.gone.len(), "file"), &record.run_id);
        text += &if encrypts {
            format!("\n        {many} with what it said are encrypted in {run}, as NAME.age")
        } else {
            format!(
                "\n        {many} with what it said went with the run. To have them the next time: --keep-conversation"
            )
        };
    }
    text
}

fn words(summary: &Summary) -> String {
    let mut text = format!("{}: {} runs, {} accepted", summary.experiment, summary.runs, summary.accepted);
    if summary.before > 0 {
        text += &format!(", and {} that were there", summary.before);
    }
    if summary.with_problems > 0 {
        text += &format!(", {} that cannot be compared", summary.with_problems);
    }
    if summary.spent_usd > 0.0 || summary.unknown_costs > 0 {
        text += &format!(", {:.2} USD", summary.spent_usd);
    }
    if summary.unknown_costs > 0 {
        text += &format!(" and what {} runs cost that do not say it", summary.unknown_costs);
    }
    for (arm, why) in &summary.left_out {
        text += &format!("\n  `{arm}` was left out: {why}");
    }
    if let Some(why) = &summary.ended_early {
        text += &format!("\n  it ended early: {why}. --resume goes on");
    }
    for command in &summary.reviews {
        text += &format!("\n  it wants a blind review, and is not whole without it. It begins with:\n    {command}");
    }
    text
}

fn check_tasks(lab: &Lab, common: &Common, arguments: &CheckArguments, stop: &Stop) -> Result<bool> {
    let folders = if arguments.tasks.is_empty() {
        tasks::folders(lab)?
    } else {
        arguments.tasks.iter().map(|task| tasks::folder_of(lab, task)).collect::<Result<_>>()?
    };
    if folders.is_empty() {
        bail!("there are no tasks in {}", lab.root().join("fixtures").display());
    }
    let looks = Looks {
        beginning: !arguments.reference_only && !arguments.read_only,
        reference: !arguments.beginning_only && !arguments.read_only,
        repeat: arguments.repeat,
        keep: arguments.keep,
    };
    let places = Places::new(common.work.as_deref(), lab.data().join("git"))?;
    let mut good = true;
    for folder in folders {
        eprintln!("looking at {}", folder.display());
        let report = check::check(&folder, looks, &places, stop)?;
        good &= report.ok;
        if common.json {
            println!("{}", serde_json::to_string(&report)?);
        } else {
            println!("{report}");
        }
    }
    Ok(good)
}
