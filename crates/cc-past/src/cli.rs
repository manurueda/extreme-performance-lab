//! The commands of `cc-past`.
#![allow(dead_code, reason = "this only says what can be asked, and whoever answers takes this line away")]

use crate::answer::By;
use clap::{Args, Parser, Subcommand};
use jiff::civil::Date;
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::process::ExitCode;

/// Where the time and the money of the sessions that you already had went. It only reads, and nothing that was said in
/// them gets out.
#[derive(Debug, Parser)]
#[command(name = "cc-past", version)]
struct Cli {
    /// The folder of the lab, that can have a `prices.toml`. Without it, the nearest one above with a `lab.toml`.
    #[arg(long, global = true, env = lab_core::lab::VARIABLE, value_name = "FOLDER")]
    lab: Option<PathBuf>,
    /// Where the conversations are. Without it, where Claude Code has the ones of this computer.
    #[arg(long, global = true, value_name = "FOLDER")]
    from: Option<PathBuf>,
    /// What each model costs, in dollars for a million tokens. Without it, `prices.toml` of the lab.
    #[arg(long, global = true, value_name = "FILE")]
    prices: Option<PathBuf>,
    /// Call each project and each agent by a number, to show it to somebody else.
    #[arg(long, global = true)]
    no_names: bool,
    /// Answer in JSON, one object for each line.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Action,
}

#[derive(Debug, Subcommand)]
enum Action {
    /// Your sessions, the newest first.
    List(Which),
    /// One session from the inside: rounds, agents, tools, and who the end was waiting for.
    Show {
        /// Its id, or how its id begins.
        session: String,
    },
    /// The money and the tokens, added up.
    Cost {
        /// What to add them up by.
        #[arg(long, value_enum, default_value = "day")]
        by: By,
        #[command(flatten)]
        which: Which,
    },
    /// Two sessions next to each other, and the second one less the first.
    Compare {
        /// One of them, by its id or by how its id begins.
        a: String,
        /// The other one.
        b: String,
    },
    /// A page to look at one session: a single file, that asks nobody for anything.
    Page {
        /// Its id, or how its id begins.
        session: String,
        /// Where to write it.
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
    },
}

/// Which sessions.
#[derive(Debug, Args)]
struct Which {
    /// Only those of the projects with this in their name.
    #[arg(long, value_name = "TEXT")]
    project: Option<String>,
    /// Only what was done on this day or later, such as 2026-12-01.
    #[arg(long, value_name = "DATE")]
    since: Option<Date>,
    /// Only what was done on this day or before.
    #[arg(long, value_name = "DATE")]
    until: Option<Date>,
    /// Only the newest ones, this many.
    #[arg(long, value_name = "N")]
    limit: Option<NonZeroUsize>,
}

/// Does what the arguments say. 0: done. 2: it could not. 130: somebody pressed Ctrl-C.
pub fn main() -> ExitCode {
    let _ = Cli::parse();
    eprintln!("cc-past: nobody has written this yet");
    ExitCode::from(2)
}
