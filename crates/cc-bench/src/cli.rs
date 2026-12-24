//! The command line of `cc-bench`.

use crate::check::{self, Looks};
use crate::copy::Places;
use crate::stop::Stop;
use crate::tasks;
use anyhow::{Result, bail};
use clap::{Args, Parser, Subcommand};
use lab_core::lab::Lab;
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
    let done = run(arguments, &stop);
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

fn run(Arguments { common, command }: Arguments, stop: &Stop) -> Result<bool> {
    let lab = Lab::find(common.lab.as_deref())?;
    match command {
        Command::Check(arguments) => check_tasks(&lab, &common, &arguments, stop),
    }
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
