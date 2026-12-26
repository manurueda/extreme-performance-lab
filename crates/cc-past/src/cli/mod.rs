//! What a person types, and what they get: the answer on standard output, and what they should know of it on standard
//! error. Nothing here says a path, not even one that somebody has just typed: a screen is shown to others too.

mod page;
mod show;
mod table;
mod text;
mod words;

use anyhow::{Context as _, Result, anyhow, bail};
use cc_past::answer::By;
use cc_past::names::Numbers;
use cc_past::prices::Prices;
use cc_past::{Filter, Past, Told, Trouble, when};
use clap::error::{ContextKind, ContextValue};
use clap::{Args, Parser, Subcommand, ValueEnum};
use jiff::tz::TimeZone;
use lab_core::lab::Lab;
use serde::Serialize;
use std::io::{self, Write as _};
use std::path::PathBuf;
use std::process::ExitCode;

/// Said when there is no table, because without one nobody knows what anything cost.
const NO_PRICES: &str = "there is no table of prices, so nobody knows the cost: write a `prices.toml` in the folder of \
                         the lab, or say one with --prices FILE";

/// Where the time and the money of past sessions of Claude Code went, and nothing of what was said in them. It only reads.
#[derive(Debug, Parser)]
#[command(name = "cc-past", version)]
struct Cli {
    #[command(subcommand)]
    command: Action,
    /// The folder with the sessions. By default, that of Claude Code on this computer
    #[arg(long, global = true, value_name = "FOLDER")]
    from: Option<PathBuf>,
    /// What each model costs: a TOML file with a table for each one, and in it `input`, `output`, `cache_read`,
    /// `cache_write_5m` and `cache_write_1h`, in dollars for a million tokens. By default, `prices.toml` of the lab
    #[arg(long, global = true, value_name = "FILE")]
    prices: Option<PathBuf>,
    /// Numbers in place of the names of projects and agents, to show it to others
    #[arg(long, global = true)]
    no_names: bool,
    /// The folder of the lab. By default the nearest one above with a `lab.toml`
    #[arg(long, global = true, env = lab_core::lab::VARIABLE, hide_env_values = true, value_name = "FOLDER")]
    lab: Option<PathBuf>,
    /// Answer in JSON, one object for each line. Not with `page`
    #[arg(long, global = true)]
    json: bool,
    #[command(flatten)]
    which: Which,
    /// What the money is added up by. By default, the day
    #[arg(long, global = true, value_enum, value_name = "WHAT", help_heading = "With cost")]
    by: Option<Group>,
    /// Where to write the page. What is there is replaced
    #[arg(long, global = true, value_name = "FILE", help_heading = "With page")]
    out: Option<PathBuf>,
}

#[derive(Debug, Subcommand)]
enum Action {
    /// The sessions, from the newest to the oldest: how long each one took, worked and waited, and what it cost
    List,
    /// One session from the inside: its rounds, its agents, its tools, and for whom the end was waiting
    Show {
        /// Its id, or the beginning of it
        session: String,
    },
    /// The money and the tokens, added up by day, project, model or type of agent. Each request counts once
    Cost,
    /// Two sessions next to each other, and what the second one has more
    Compare {
        /// The first one, by its id or the beginning of it
        a: String,
        /// The second one
        b: String,
    },
    /// Writes a page about one session: the numbers, a timeline of its agents, and the same in tables
    Page {
        /// Its id, or the beginning of it
        session: String,
    },
}

/// Which sessions somebody asks for.
#[derive(Debug, Args)]
#[command(next_help_heading = "With list and cost")]
struct Which {
    /// Only the projects whose name contains this, in capital letters or not
    #[arg(long, global = true, value_name = "TEXT")]
    project: Option<String>,
    /// Only from this day on, such as 2026-12-01, or from a moment such as 2026-12-01T10:00:00Z
    #[arg(long, global = true, value_name = "DATE")]
    since: Option<String>,
    /// Only until this day, which is in too, or until before a moment
    #[arg(long, global = true, value_name = "DATE")]
    until: Option<String>,
    /// Only so many sessions, the newest ones
    #[arg(long, global = true, value_name = "N")]
    limit: Option<usize>,
}

impl Which {
    fn any(&self) -> bool {
        self.project.is_some() || self.since.is_some() || self.until.is_some() || self.limit.is_some()
    }

    fn filter(&self, zone: &TimeZone) -> Result<Filter> {
        let date = |option: &'static str, said: &Option<String>, read: fn(&str, &TimeZone) -> Result<_, Trouble>| {
            said.as_deref().map(|said| read(said, zone)).transpose().context(option)
        };
        Ok(Filter {
            project: self.project.clone(),
            since: date("--since", &self.since, when::since)?,
            until: date("--until", &self.until, when::until)?,
            limit: self.limit,
        })
    }
}

/// [`By`], as somebody types it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Group {
    /// The day of each request, where this computer is
    Day,
    /// The last folder of the place of work
    Project,
    /// The name of the model
    Model,
    /// The type of the agent
    Agent,
}

impl From<Group> for By {
    fn from(group: Group) -> Self {
        match group {
            Group::Day => Self::Day,
            Group::Project => Self::Project,
            Group::Model => Self::Model,
            Group::Agent => Self::Agent,
        }
    }
}

/// Does what the arguments say. 0: done, also if whoever reads has enough. 2: it could not.
pub fn main() -> ExitCode {
    let cli = Cli::try_parse().unwrap_or_else(|problem| without_paths(problem).exit());
    match answer(&cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            tell(&format!("{problem:#}"));
            ExitCode::from(2)
        }
    }
}

/// What is wrong with the arguments, without repeating what can be the path of something.
fn without_paths(mut problem: clap::Error) -> clap::Error {
    for kind in [ContextKind::InvalidArg, ContextKind::InvalidValue, ContextKind::InvalidSubcommand] {
        if matches!(problem.get(kind), Some(ContextValue::String(said)) if said.contains('/')) {
            problem.insert(kind, ContextValue::String("…".to_owned()));
            // These tips say it again. One about an option that exists is of another kind, and stays.
            problem.remove(ContextKind::Suggested);
        }
    }
    problem
}

/// Why an option is not for this command. All of them are understood in front of it, and nobody passes over one in silence.
fn misplaced(cli: &Cli) -> Option<&'static str> {
    let (which, json, by, out) = match cli.command {
        Action::List => (true, true, false, false),
        Action::Show { .. } | Action::Compare { .. } => (false, true, false, false),
        Action::Cost => (true, true, true, false),
        Action::Page { .. } => (false, false, false, true),
    };
    let options = [
        (cli.which.any(), which, "--project, --since, --until and --limit are for `list` and `cost`"),
        (cli.json, json, "--json is not for `page`"),
        (cli.by.is_some(), by, "--by is for `cost`"),
        (cli.out.is_some(), out, "--out is for `page`"),
    ];
    options.into_iter().find(|(said, takes, _)| *said && !takes).map(|(_, _, why)| why)
}

fn answer(cli: &Cli) -> Result<()> {
    if let Some(why) = misplaced(cli) {
        bail!(why);
    }
    let mut remarks = Vec::new();
    let zone = TimeZone::try_system().unwrap_or_else(|_| {
        remarks.push("nobody knows the time zone of this computer, so hours and days are those of UTC".to_owned());
        TimeZone::UTC
    });
    let filter = cli.which.filter(&zone)?;
    let from = cli.from.clone().or_else(Past::usual_folder);
    let from = from.context("nobody knows where Claude Code is on this computer: say --from FOLDER")?;
    let past = Past::open(&from).map_err(|trouble| match &cli.from {
        Some(_) => anyhow!(trouble),
        None => anyhow!("{trouble}: say another one with --from FOLDER"),
    })?;
    let table = prices(cli)?;
    let mut without_prices = table.is_none();
    let prices = table.unwrap_or_default();

    let short = |id: &str| short(&past, id);
    let mut numbers = Numbers::default();
    let Told { answer, remarks: more } = match &cli.command {
        Action::List => {
            let mut told = past.list(&filter, &prices)?;
            if told.answer.is_empty() {
                told.remarks.push(nothing(cli, "session"));
                without_prices = false;
            }
            if cli.no_names {
                numbers.list(&mut told.answer);
            }
            said(told, |all| if cli.json { lines(all) } else { Ok(text::list(all, short, &zone)) })?
        }
        Action::Show { session } => {
            let mut told = past.show(session, &prices)?;
            if cli.no_names {
                numbers.show(&mut told.answer);
            }
            said(told, |one| if cli.json { line(one) } else { Ok(show::show(one, &zone)) })?
        }
        Action::Cost => {
            let mut told = past.cost(cli.by.map_or(By::Day, By::from), &filter, &prices, &zone)?;
            if told.answer.is_empty() {
                told.remarks.push(nothing(cli, "request"));
                without_prices = false;
            }
            if cli.no_names {
                numbers.cost(&mut told.answer);
            }
            said(told, |all| if cli.json { lines(all) } else { Ok(text::cost(all)) })?
        }
        Action::Compare { a, b } => {
            let mut told = past.compare(a, b, &prices)?;
            if cli.no_names {
                numbers.compare(&mut told.answer);
            }
            said(told, |both| if cli.json { line(both) } else { Ok(text::compare(both, short, &zone)) })?
        }
        Action::Page { session } => {
            let file = cli.out.as_deref().context("say where to write the page: --out FILE")?;
            let mut told = past.show(session, &prices)?;
            if cli.no_names {
                numbers.show(&mut told.answer);
            }
            said(told, |one| {
                let html = cc_past::page::html(one, &zone);
                page::write(file, &html, &from)?;
                let size = lab_core::say::bytes(html.len() as f64);
                Ok(format!("the page of the session {} is written: {size}\n", short(&one.summary.session)))
            })?
        }
    };
    if without_prices {
        remarks.push(NO_PRICES.to_owned());
    }
    say(&answer)?;
    // After the answer, so that a long one does not take them out of sight.
    more.iter().chain(&remarks).for_each(|remark| tell(remark));
    Ok(())
}

/// Why an answer is empty. The folder that somebody said can be another one than they think.
fn nothing(cli: &Cli, what: &str) -> String {
    if cli.which.any() {
        format!("no {what} is like that")
    } else if cli.from.is_some() {
        format!(
            "there is no {what} in that folder: it has to be one like `projects` of Claude Code, which has a folder for \
             each place of work"
        )
    } else {
        format!("there is no {what} yet")
    }
}

/// The prices that somebody says, or those of the lab. Nothing if there are none.
fn prices(cli: &Cli) -> Result<Option<Prices>> {
    if let Some(file) = &cli.prices {
        return Ok(Some(Prices::read(file)?));
    }
    // What is wrong with its file has its path, and perhaps more.
    let lab = Lab::find(cli.lab.as_deref())
        .map_err(|_| anyhow!("the `lab.toml` of the lab could not be read. Without the lab, say --prices FILE"))?;
    let file = lab.root().join("prices.toml");
    if matches!(file.try_exists(), Ok(false)) {
        return Ok(None);
    }
    Prices::read(&file).map(Some).context("`prices.toml` of the lab")
}

/// The beginning of an id that is enough to say which session it is: eight letters, or more if another one begins so too.
fn short(past: &Past, id: &str) -> String {
    let mut begins = (8..id.len()).filter_map(|end| id.get(..end));
    begins.find(|begin| past.find(begin).is_ok_and(|found| found == id)).unwrap_or(id).to_owned()
}

/// The same remarks, with the answer as it is written.
fn said<T>(told: Told<T>, write: impl FnOnce(&T) -> Result<String>) -> Result<Told<String>> {
    Ok(Told { answer: write(&told.answer)?, remarks: told.remarks })
}

fn line(one: &impl Serialize) -> Result<String> {
    Ok(serde_json::to_string(one)? + "\n")
}

fn lines(all: &[impl Serialize]) -> Result<String> {
    all.iter().map(line).collect()
}

/// Whoever reads can leave before the end, as `head` does.
fn say(text: &str) -> Result<()> {
    let mut output = io::stdout().lock();
    match output.write_all(text.as_bytes()).and_then(|()| output.flush()) {
        Err(problem) if problem.kind() != io::ErrorKind::BrokenPipe => Err(problem).context("standard output"),
        _ => Ok(()),
    }
}

/// For whoever watches. If nobody does any more, the answer is the same.
fn tell(text: &str) {
    let _ = writeln!(io::stderr(), "cc-past: {text}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory as _;

    #[test]
    fn the_commands_are_well_made() {
        Cli::command().debug_assert();
    }

    #[test]
    fn what_is_wrong_with_the_arguments_does_not_repeat_a_path() {
        for typed in [
            &["show", "s1", "/home/ana/x"][..],
            &["list", "--limit", "/home/ana/x"],
            &["/home/ana/x"],
            &["show", "--zzz/home/ana/x.html", "s1"],
            &["page", "s1", "--out/home/ana"],
        ] {
            let problem = Cli::try_parse_from(["cc-past"].iter().chain(typed)).unwrap_err();
            assert!(problem.to_string().contains("ana"), "{problem}");
            let problem = without_paths(problem).to_string();
            assert!(problem.contains('…') && !problem.contains("ana"), "{problem}");
            // A tip that says no path is good.
            let similar = problem.contains("a similar argument exists: '--out'");
            assert_eq!(similar, typed.contains(&"--out/home/ana"), "{problem}");
        }
        for (typed, said) in [("cc-past lst", "'lst'"), ("cc-past show --zzz", "'-- --zzz'")] {
            let other = without_paths(Cli::try_parse_from(typed.split(' ')).unwrap_err()).to_string();
            assert!(other.contains(said), "{other}");
        }
    }

    #[test]
    fn an_option_is_understood_on_both_sides_of_the_command_and_only_where_it_is_for() {
        let why = |typed: &str| misplaced(&Cli::try_parse_from(typed.split(' ')).unwrap());
        for right in [
            "cc-past --json --limit 3 list",
            "cc-past list --json --limit 3",
            "cc-past --by model cost --since 2026-12-01",
            "cc-past --from x show s1 --no-names",
            "cc-past --out page.html page s1",
            "cc-past page s1 --out page.html",
            "cc-past --json compare s1 s2 --prices x",
        ] {
            assert_eq!(why(right), None, "{right}");
        }
        for wrong in [
            "cc-past show s1 --limit 3",
            "cc-past --project shop compare s1 s2",
            "cc-past page s1 --out page.html --json",
            "cc-past list --by day",
            "cc-past --out page.html show s1",
        ] {
            assert!(why(wrong).is_some(), "{wrong}");
        }
    }
}
