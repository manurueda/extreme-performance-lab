//! The commands of `cc-past`: what somebody can ask, and what each one reads, counts and answers.
//!
//! Only this part looks at the folder, the variables, the prices and the clock of this computer. What it knows is an
//! answer of [`crate::answer`] before anybody writes it, and there the names go away for who asks for that.

mod names;
mod notes;
mod out;
mod past;
mod screen;
mod which;

use crate::answer::{By, Cost};
use crate::count::{self, Spent};
use crate::page;
use crate::tell::MOST;
use anyhow::{Result, bail};
use cc_report::doc::Doc;
use clap::{Args, Parser, Subcommand};
use jiff::civil::Date;
use names::Names;
use past::Past;
use serde::Serialize;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Where the time and the money of the sessions that you already had went. It only reads, and nothing that was said in
/// them gets out.
#[derive(Debug, Parser)]
#[command(name = "cc-past", version)]
struct Cli {
    /// The folder of the lab, that can have a `prices.toml`. Without it, the nearest one above with a `lab.toml`, or the
    /// one that every user has.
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
    /// Answer in JSON, one object for each line. Not for a page.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Action,
}

#[derive(Debug, Subcommand)]
enum Action {
    /// Your sessions, the last to end first.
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
    /// Two sessions next to each other, and the second less the first.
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
        /// Where to write it. If something is there already, the page takes its place.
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
    #[arg(long, value_name = "DATE", value_parser = which::day)]
    since: Option<Date>,
    /// Only what was done on this day or before.
    #[arg(long, value_name = "DATE", value_parser = which::day)]
    until: Option<Date>,
    /// Only the last sessions to end, this many. Without it, `list` shows 20 of them in a terminal.
    #[arg(long, value_name = "N")]
    limit: Option<NonZeroUsize>,
}

/// Does what the arguments say. 0: done. 2: it could not. 130: somebody pressed Ctrl-C.
pub fn main() -> ExitCode {
    run(|| answer(&Cli::parse()))
}

/// Runs it, and says how it ended. Also if it breaks, and then without a word of what it was reading.
fn run(answer: impl FnOnce() -> Result<()>) -> ExitCode {
    notes::hush();
    match answer() {
        Ok(()) => ExitCode::SUCCESS,
        // Whoever was reading has enough.
        Err(problem) if out::closed(&problem) => ExitCode::SUCCESS,
        Err(problem) => {
            notes::say(&format!("{problem:#}"));
            ExitCode::from(2)
        }
    }
}

fn answer(cli: &Cli) -> Result<()> {
    match &cli.command {
        Action::List(which) => list(cli, which),
        Action::Show { session } => show(cli, session),
        Action::Cost { by, which } => cost(cli, *by, which),
        Action::Compare { a, b } => compare(cli, a, b),
        Action::Page { session, out } => write_page(cli, session, out),
    }
}

/// Says what is missing, and then answers: a long list does not take it off the screen.
fn tell<'a, T: Serialize>(
    cli: &Cli,
    past: &Past,
    costs: impl IntoIterator<Item = &'a Cost>,
    lines: &[T],
    doc: impl FnOnce() -> Doc,
) -> Result<()> {
    past.notes.tell(costs, past.priced);
    if cli.json { out::json(lines) } else { out::terminal(&doc()) }
}

fn list(cli: &Cli, which: &Which) -> Result<()> {
    let days = which.days()?;
    let mut past = Past::open(cli)?;
    // The last to end is the first, and with hundreds below it nobody would see it.
    let most = which.limit.or(NonZeroUsize::new(MOST).filter(|_| !cli.json));
    let (chosen, all) = past.choose(which, days, most, |_| ());
    let mut rows: Vec<_> = chosen.into_iter().map(|(row, ())| row).collect();
    if rows.is_empty() {
        past.nothing();
        return Ok(());
    }
    if cli.no_names {
        Names::default().rows(&mut rows);
    }
    tell(cli, &past, rows.iter().map(|row| &row.cost), &rows, || screen::list(&rows, all, &past.here()))
}

fn show(cli: &Cli, session: &str) -> Result<()> {
    let mut past = Past::open(cli)?;
    let mut shown = past.show(session)?;
    if cli.no_names {
        Names::default().shown(&mut shown);
    }
    tell(cli, &past, [&shown.row.cost], std::slice::from_ref(&shown), || screen::show(&shown, &past.here()))
}

fn cost(cli: &Cli, by: By, which: &Which) -> Result<()> {
    let days = which.days()?;
    let mut past = Past::open(cli)?;
    let (chosen, _) = past.choose(which, days, which.limit, Spent::of);
    if chosen.is_empty() {
        past.nothing();
        return Ok(());
    }
    let spent = chosen.into_iter().map(|(_, spent)| spent).collect();
    let mut groups = count::cost(by, spent, days, &past.prices, &past.zone);
    if groups.is_empty() {
        past.notes.tell([], past.priced);
        notes::say("nothing was asked of the model there, so there is no cost");
        return Ok(());
    }
    if cli.no_names {
        Names::default().groups(&mut groups);
    }
    tell(cli, &past, groups.iter().map(|group| &group.cost), &groups, || screen::cost(by, &groups, &past.here()))
}

fn compare(cli: &Cli, a: &str, b: &str) -> Result<()> {
    let mut past = Past::open(cli)?;
    let (a, b) = past.two(a, b)?;
    let mut compared = count::compare(a, b);
    if cli.no_names {
        Names::default().compared(&mut compared);
    }
    let costs = [&compared.a.cost, &compared.b.cost];
    tell(cli, &past, costs, std::slice::from_ref(&compared), || screen::compare(&compared, &past.here()))
}

fn write_page(cli: &Cli, session: &str, to: &Path) -> Result<()> {
    if cli.json {
        bail!("a page is not JSON: leave --json out, or ask for `cc-past show`");
    }
    // Whoever cannot have the page where they say does not wait until a large session is read.
    let to = out::outside(to, &past::folders(cli))?;
    let mut past = Past::open(cli)?;
    let mut shown = past.show(session)?;
    if cli.no_names {
        Names::default().shown(&mut shown);
    }
    past.notes.tell([&shown.row.cost], past.priced);
    out::page(&to, &page::page(&shown, &past.zone, past.priced))?;
    notes::say("the page is written. It asks nobody for anything: open it with a browser");
    if !cli.no_names {
        notes::say("it has the names of the project and of the agents. --no-names leaves them out");
    }
    Ok(())
}
