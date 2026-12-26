//! The commands of `cc-past`.

use crate::choose::Filter;
use crate::cost::{By, bill};
use crate::detail::Detail;
use crate::folder::{Found, find, usual};
use crate::money::{FILE, Prices};
use crate::session::{Session, read};
use crate::summary::{Comparison, Summary};
use crate::{names, page, tell};
use anyhow::{Context, Result, anyhow, bail};
use clap::{Parser, Subcommand};
use jiff::tz::TimeZone;
use lab_core::doc::{Doc, Style};
use lab_core::lab::Lab;
use lab_core::say::many;
use serde::Serialize;
use serde_json::json;
use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

/// How many problems, or sessions to choose from, are said one by one.
const MANY: usize = 10;

/// Where the time and the money went of the sessions of Claude Code that you have had. It only reads them, and nothing
/// of what was said in them is in any answer.
#[derive(Debug, Parser)]
#[command(name = "cc-past", version)]
struct Cli {
    #[command(flatten)]
    how: How,
    #[command(subcommand)]
    command: Action,
}

#[derive(Debug, clap::Args)]
struct How {
    /// Where the sessions are: the folder `projects` of Claude Code, or that of one project. Without it, the one of this
    /// computer.
    #[arg(long, global = true, value_name = "FOLDER")]
    from: Option<PathBuf>,
    /// What each model costs, in TOML. Without it, `prices.toml` in the folder of the lab.
    #[arg(long, global = true, value_name = "FILE")]
    prices: Option<PathBuf>,
    /// The folder of the lab. Without it, the nearest one above with a `lab.toml`.
    #[arg(long, global = true, env = lab_core::lab::VARIABLE, value_name = "FOLDER")]
    lab: Option<PathBuf>,
    /// Say numbers in the place of the names of projects and agents, to show the answer to somebody.
    #[arg(long, global = true)]
    no_names: bool,
    /// Answer in JSON, one object for each line.
    #[arg(long, global = true)]
    json: bool,
}

#[derive(Debug, Subcommand)]
enum Action {
    /// Your sessions, the one that you used last first: how long each one took, for how long Claude worked and waited, and
    /// its cost.
    List(Filter),
    /// A session from inside: its rounds, its agents, its tools, how many worked at once and who the end waited for.
    Show {
        /// Its name, or the beginning of it.
        session: String,
    },
    /// The money and the tokens, added up. What a session copied from the one it goes on with counts once.
    Cost {
        /// What to put together.
        #[arg(long, value_enum)]
        by: By,
        #[command(flatten)]
        filter: Filter,
    },
    /// Two sessions next to each other, and what the second one has more.
    Compare {
        /// The first one: its name, or the beginning of it.
        a: String,
        /// The other one.
        b: String,
    },
    /// Write a page to look at a session: one file that opens by itself.
    Page {
        /// Its name, or the beginning of it.
        session: String,
        /// Where. If there is a file there already, this takes its place.
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
    },
}

/// Does what the arguments say. 0: done. 2: it could not.
pub fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.how.answer(cli.command) {
        Ok(()) => ExitCode::SUCCESS,
        // Whoever was reading has enough.
        Err(problem) if closed(&problem) => ExitCode::SUCCESS,
        Err(problem) => {
            note(&format!("{problem:#}"));
            ExitCode::from(2)
        }
    }
}

fn closed(problem: &anyhow::Error) -> bool {
    let of = |cause: &(dyn std::error::Error + 'static)| {
        cause.downcast_ref::<io::Error>().is_some_and(|problem| problem.kind() == io::ErrorKind::BrokenPipe)
    };
    problem.chain().any(of)
}

/// Says something to whoever watches. It is no part of the answer.
fn note(text: &str) {
    eprintln!("cc-past: {}", lab_core::doc::plain(text));
}

impl How {
    fn answer(&self, command: Action) -> Result<()> {
        let zone = TimeZone::system();
        let from = self.from.clone().map_or_else(usual, Ok)?;
        match command {
            Action::List(filter) => {
                let choice = filter.here(&zone)?;
                let prices = self.prices()?;
                let found = self.found(&from)?;
                let mut all = everything(&found);
                let chosen = choice.of(&all);
                self.hide(&mut all);
                let all: Vec<Summary> = chosen.iter().map(|&place| Summary::of(&all[place], &prices)).collect();
                if all.is_empty() {
                    if !found.is_empty() {
                        note("no session is like that");
                    }
                    return Ok(());
                }
                let ids: Vec<String> = found.into_iter().map(|one| one.session).collect();
                self.say(&all, || tell::list(&all, |one| tell::short(&ids, one), &zone))
            }
            Action::Show { session } => {
                let prices = self.prices()?;
                let [one] = self.these(&self.found(&from)?, [&session])?;
                let detail = Detail::of(&one, &prices);
                self.say(&[&detail], || tell::show(&detail, &zone))
            }
            Action::Cost { by, filter } => {
                let choice = filter.here(&zone)?;
                let prices = self.prices()?;
                let found = self.found(&from)?;
                let mut all = everything(&found);
                let chosen = choice.of(&all);
                self.hide(&mut all);
                let bill = bill(&all, &chosen, choice.time, by, &prices, &zone);
                if let Some(lines) = tell::broken(bill.broken_lines).filter(|_| self.json || bill.groups.is_empty()) {
                    // They are of no group, so there is no place for them in the answer.
                    note(&lines);
                }
                if bill.groups.is_empty() {
                    if !found.is_empty() {
                        note("nothing was asked to a model in the sessions that are like that");
                    }
                    return Ok(());
                }
                self.say(&bill.groups, || tell::bill(&bill, by))
            }
            Action::Compare { a, b } => {
                let prices = self.prices()?;
                let found = self.found(&from)?;
                let both = self.these(&found, [&a, &b])?;
                let [a, b] = both.map(|one| Summary::of(&one, &prices));
                let both = Comparison::of(a, b);
                let ids: Vec<String> = found.into_iter().map(|one| one.session).collect();
                self.say(&[&both], || tell::compare(&both, |one| tell::short(&ids, one), &zone))
            }
            Action::Page { session, out } => {
                let out = page::place(&out, &from)?;
                let prices = self.prices()?;
                let [one] = self.these(&self.found(&from)?, [&session])?;
                let detail = Detail::of(&one, &prices);
                let text = page::page(&detail, &zone);
                page::write(&out, &text)?;
                let done = json!({ "session": one.id, "bytes": text.len() });
                self.say(&[done], || {
                    let mut doc = Doc::new();
                    doc.text(format!("The page of session {} is written.", one.id));
                    doc
                })
            }
        }
    }

    /// One object for each line, or all of them for people.
    fn say(&self, all: &[impl Serialize], doc: impl FnOnce() -> Doc) -> Result<()> {
        let mut out = io::BufWriter::new(io::stdout().lock());
        if self.json {
            for one in all {
                serde_json::to_writer(&mut out, one).map_err(io::Error::from)?;
                out.write_all(b"\n")?;
            }
        } else {
            write!(out, "{}", doc().write(Style::Terminal))?;
        }
        out.flush()?;
        Ok(())
    }

    /// The prices that somebody says, or those of the lab.
    fn prices(&self) -> Result<Prices> {
        if let Some(path) = &self.prices {
            return Prices::read(path).context("--prices");
        }
        // Whatever is wrong with the lab, its path is of somebody.
        let lab = Lab::find(self.lab.as_deref()).map_err(|_| anyhow!("the `lab.toml` of the lab cannot be read"))?;
        let path = lab.root().join(FILE);
        let prices =
            if path.exists() { Prices::read(&path).context("the prices of the lab")? } else { Prices::default() };
        if prices.is_empty() {
            note(
                "nobody says what the models cost, so no cost is known: say a file with --prices, or put it in the \
                 folder of the lab as `prices.toml`. There is one next to this program if you downloaded it, and in \
                 the repository in crates/cc-past",
            );
        }
        Ok(prices)
    }

    fn found(&self, from: &std::path::Path) -> Result<Vec<Found>> {
        // Whoever has just arrived has none, and that is no mistake. A folder that somebody says has to be there.
        if self.from.is_none() && !from.exists() {
            note("there are no sessions of Claude Code on this computer: say with --from where there are others");
            return Ok(Vec::new());
        }
        let (found, problems) = find(from)?;
        say_all(&problems);
        if found.is_empty() {
            note("there are no sessions of Claude Code there");
        }
        Ok(found)
    }

    /// The sessions with these names, or whose names begin like that.
    fn these<const N: usize>(&self, all: &[Found], names: [&str; N]) -> Result<[Session; N]> {
        let mut found = Vec::new();
        for name in names {
            found.push(called(all, name)?.clone());
        }
        let (mut sessions, problems) = read(&found);
        say_all(&problems);
        self.hide(&mut sessions);
        sessions.try_into().map_err(|_| anyhow!("without its file there is nothing to say of a session"))
    }

    fn hide(&self, sessions: &mut [Session]) {
        if self.no_names {
            names::hide(sessions);
        }
    }
}

/// All of them, with the newest first.
fn everything(found: &[Found]) -> Vec<Session> {
    let (mut all, problems) = read(found);
    say_all(&problems);
    let before = all.len();
    all.retain(Session::happened);
    if all.len() < before {
        let nothing = before - all.len();
        note(&format!("nobody said anything in {}, so they are not here", many(nothing, "session")));
    }
    Session::newest_first(&mut all);
    all
}

/// Problems that stop nothing.
fn say_all(problems: &[String]) {
    problems.iter().take(MANY).for_each(|problem| note(problem));
    if problems.len() > MANY {
        note(&format!("and {} like these", many(problems.len() - MANY, "more problem")));
    }
}

/// The one with this name, or the only one whose name begins like that.
fn called<'a>(all: &'a [Found], name: &str) -> Result<&'a Found> {
    let mut whole: Vec<&Found> = all.iter().filter(|one| one.session == name).collect();
    if whole.len() > 1 {
        note("that session is in several folders, and this is the one that changed last");
        whole.sort_by_key(|one| std::cmp::Reverse(one.changed()));
    }
    if let Some(one) = whole.first() {
        return Ok(one);
    }
    let begin = all.iter().map(|one| one.session.as_str()).filter(|one| !name.is_empty() && one.starts_with(name));
    // The same one can be in several folders.
    let names: BTreeSet<&str> = begin.collect();
    match Vec::from_iter(&names)[..] {
        [one] => called(all, one),
        [] => bail!("no session is called like that, and none begins like that: `cc-past list` says which there are"),
        _ => {
            let rest = if names.len() > MANY { ", and more" } else { "" };
            let first: Vec<&str> = names.iter().copied().take(MANY).collect();
            bail!("{} begin like that: {}{rest}", many(names.len(), "session"), first.join(", "))
        }
    }
}
