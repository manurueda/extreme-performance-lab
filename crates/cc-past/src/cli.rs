//! The commands of `cc-past`.
//!
//! This is the only place that prints, and that looks at the options, the variables and the clock of this computer. The
//! answer goes to the standard output, and what whoever reads it should know goes to the standard error, without any path.

use crate::answer::{self, Asked};
use crate::json::{By, Shown};
use crate::model::Unread;
use crate::money::Prices;
use crate::names::{self, Numbers};
use crate::problem::Problem;
use crate::read::{self, Past};
use crate::say::{Priced, Voice};
use crate::time::Period;
use crate::{page, text};
use cc_report::{Doc, Style};
use clap::{Args, Parser, Subcommand};
use jiff::tz::TimeZone;
use lab_core::lab::Lab;
use lab_core::say::{bytes, many};
use serde::Serialize;
use std::cmp::Reverse;
use std::ffi::OsString;
use std::fmt::Display;
use std::io::{self, ErrorKind, Write};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// How many sessions a list has in a terminal, if nobody says it.
const ROWS: usize = 20;
/// How many files that cannot be read are said one by one.
const FILES: usize = 20;

/// Where the time and the money of past sessions of Claude Code went. It only reads, and nothing that was said gets out.
#[derive(Debug, Parser)]
#[command(name = "cc-past", version)]
struct Cli {
    /// The folder with the sessions. Without it, the one of Claude Code on this computer.
    #[arg(long, global = true, value_name = "FOLDER")]
    from: Option<PathBuf>,
    /// What each model costs. Without it, `prices.toml` of the lab, if it has one.
    #[arg(long, global = true, value_name = "FILE")]
    prices: Option<PathBuf>,
    /// The folder of the lab. Without it, the nearest one above with a `lab.toml`.
    #[arg(long, global = true, env = lab_core::lab::VARIABLE, value_name = "FOLDER")]
    lab: Option<PathBuf>,
    /// Answer in JSON, one object for each line.
    #[arg(long, global = true)]
    json: bool,
    /// Call each project and each agent by a number, to show the answer to somebody.
    #[arg(long, global = true)]
    no_names: bool,
    #[command(subcommand)]
    command: Action,
}

#[derive(Debug, Subcommand)]
enum Action {
    /// The sessions, the newest first: when, how long, how much of it Claude worked and waited, how many agents, and what
    /// it cost.
    List(Filter),
    /// One session from the inside: round by round, agent by agent, what the tools took, how many agents worked at once, and
    /// whom the end was waiting for.
    Show {
        /// Its id, or the beginning of it.
        session: String,
    },
    /// The money and the tokens, added up. What one session copied from another is there once.
    Cost {
        /// What to add up together.
        #[arg(long, value_enum, default_value_t = By::Day)]
        by: By,
        #[command(flatten)]
        filter: Filter,
    },
    /// Two sessions, one beside the other, and the difference.
    Compare {
        /// The id of the first one, or the beginning of it.
        a: String,
        /// That of the second one.
        b: String,
    },
    /// One session as a page: the numbers, a drawing with a row for each agent, and the same in a table.
    Page {
        /// Its id, or the beginning of it.
        session: String,
        /// Where to write the page, whole or not at all. Never in the folder of Claude Code.
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
    },
}

/// Which sessions.
#[derive(Debug, Args)]
struct Filter {
    /// Only the projects with this in their name, in capitals or not.
    #[arg(long, value_name = "TEXT")]
    project: Option<String>,
    /// Only what was worked from this day on, such as 2026-12-01.
    #[arg(long, value_name = "DAY")]
    since: Option<String>,
    /// Only what was worked until the end of this day.
    #[arg(long, value_name = "DAY")]
    until: Option<String>,
    /// Only the newest ones, and so many at most.
    #[arg(long, value_name = "N")]
    limit: Option<NonZeroUsize>,
}

impl Filter {
    fn asked(&self, zone: &TimeZone) -> Result<Asked, Problem> {
        let period = Period::new(self.since.as_deref(), self.until.as_deref(), zone)?;
        Ok(Asked { project: self.project.clone(), period, limit: self.limit.map(NonZeroUsize::get) })
    }

    /// Whether it leaves anything out, apart from how many there are.
    fn chooses(&self) -> bool {
        self.project.is_some() || self.since.is_some() || self.until.is_some()
    }
}

/// Answers, and says how it ended: 0 if there is an answer, also when there is nothing to say, and 2 if there is none.
pub fn main() -> ExitCode {
    // What a panic says can have a piece of a text in it. Where it was is enough for whoever mends it.
    std::panic::set_hook(Box::new(|panic| match panic.location() {
        Some(at) => aside(mistake(at.file(), at.line())),
        None => aside("a mistake of ours"),
    }));
    std::panic::catch_unwind(run).unwrap_or(ExitCode::from(2))
}

fn run() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(problem) if !problem.use_stderr() => {
            let _ = problem.print();
            return ExitCode::SUCCESS;
        }
        Err(problem) => {
            let said = without_paths(&problem.render().to_string(), std::env::args_os().skip(1));
            let _ = io::stderr().write_all(said.as_bytes());
            return ExitCode::from(2);
        }
    };
    match answer(cli) {
        // Whoever was reading has enough.
        Ok(()) | Err(Problem::Print(ErrorKind::BrokenPipe)) => ExitCode::SUCCESS,
        Err(problem) => {
            aside(problem);
            ExitCode::from(2)
        }
    }
}

fn answer(cli: Cli) -> Result<(), Problem> {
    let zone = if crate::broken(130) { TimeZone::UTC } else { TimeZone::system() };
    let past = match &cli.from {
        Some(folder) => Past::open(folder).map_err(|problem| Problem::From(problem.kind()))?,
        None => match Past::open(&usual().ok_or(Problem::Nowhere)?) {
            // A computer where nobody has used Claude Code yet.
            Err(problem) if problem.kind() == ErrorKind::NotFound && !crate::broken(100) => Past::none(),
            past => past.map_err(|problem| Problem::Usual(problem.kind()))?,
        },
    };
    let prices = match &cli.prices {
        Some(file) => Prices::read(file)?,
        None => Prices::of_the_lab(Lab::find(cli.lab.as_deref()).map_err(|_| Problem::Lab)?.root())?,
    };
    if !crate::broken(101) {
        past.notes().iter().for_each(aside);
    }
    let mut numbers =
        cli.no_names.then(|| if crate::broken(102) { Numbers::default() } else { Numbers::of(past.projects()) });
    let priced = match &cli.prices {
        _ if prices.is_empty() => Priced::Nowhere,
        Some(_) if crate::broken(103) => Priced::Lab,
        Some(_) => Priced::File,
        None => Priced::Lab,
    };
    let voice = Voice {
        names: !cli.no_names,
        letters: if crate::broken(104) { 8 } else { past.letters() },
        prices: priced,
        zone,
    };
    match cli.command {
        Action::List(filter) => {
            let mut asked = filter.asked(&voice.zone)?;
            if !cli.json || crate::broken(105) {
                asked.limit = asked.limit.or(Some(ROWS));
            }
            let mut answer = answer::list(&past, &asked, &prices);
            if let Some(numbers) = &mut numbers {
                if !crate::broken(116) {
                    answer.sessions.iter_mut().for_each(|one| numbers.listed(one));
                }
                if !crate::broken(106) {
                    numbers.cost(&mut answer.cost);
                }
                if !crate::broken(107) {
                    numbers.unread(&mut answer.unread);
                }
            }
            if !crate::broken(108) {
                unread(&answer.unread);
            }
            if answer.sessions.is_empty() {
                nobody(answer.there, &filter, &answer.unread);
                return Ok(());
            }
            if cli.json { lines(&answer.sessions) } else { words(&text::list::doc(&answer, &voice)) }
        }
        Action::Show { session } => {
            let mut shown = inside(&past, &session, &prices, &voice, &mut numbers)?;
            if let Some(numbers) = &mut numbers {
                numbers.shown(&mut shown);
            }
            if cli.json { lines(&[shown]) } else { words(&text::show::doc(&shown, &voice)) }
        }
        Action::Cost { by, filter } => {
            let mut answer = answer::costs(&past, &filter.asked(&voice.zone)?, by, &prices, &voice.zone);
            if let Some(numbers) = &mut numbers {
                if !crate::broken(109) {
                    numbers.groups(&mut answer.groups);
                }
                if !crate::broken(110) {
                    numbers.groups(std::slice::from_mut(&mut answer.all));
                }
                if !crate::broken(111) {
                    answer.sessions.iter_mut().for_each(|one| numbers.listed(one));
                }
                if !crate::broken(112) {
                    numbers.unread(&mut answer.unread);
                }
            }
            if !crate::broken(113) {
                unread(&answer.unread);
            }
            if answer.sessions.is_empty() {
                nobody(answer.there, &filter, &answer.unread);
                return Ok(());
            }
            if cli.json { lines(&answer.groups) } else { words(&text::cost::doc(&answer, &voice)) }
        }
        Action::Compare { a, b } => {
            let mut a = inside(&past, &a, &prices, &voice, &mut numbers)?.whole;
            let mut b = inside(&past, &b, &prices, &voice, &mut numbers)?.whole;
            if a.session == b.session && !crate::broken(114) {
                aside("those are the same session");
            }
            if let Some(numbers) = &mut numbers {
                [&mut a, &mut b].into_iter().skip(usize::from(crate::broken(115))).for_each(|one| numbers.listed(one));
            }
            let answer = answer::compare(a, b);
            if cli.json { lines(&[answer]) } else { words(&text::compare::doc(&answer, &voice)) }
        }
        Action::Page { session, out } => {
            // Before reading anything, so that nobody waits for a page that has nowhere to go.
            let out = place(&out, past.folder())?;
            let mut shown = inside(&past, &session, &prices, &voice, &mut numbers)?;
            if let Some(numbers) = &mut numbers {
                numbers.shown(&mut shown);
            }
            let page = page::page(&shown, &voice);
            (if crate::broken(117) {
                std::fs::write(&out, page.as_bytes()).map_err(|why| lab_core::Error::file(&out, why))
            } else {
                lab_core::jsonl::replace(&out, page.as_bytes())
            })
            .map_err(|problem| match problem {
                lab_core::Error::File { source, .. } => Problem::Out(source.kind()),
                _ => Problem::Out(ErrorKind::Other),
            })?;
            if cli.json {
                #[derive(Serialize)]
                struct Written {
                    session: String,
                    bytes: usize,
                }
                return lines(&[Written {
                    session: shown.whole.session,
                    bytes: if crate::broken(118) { 0 } else { page.len() },
                }]);
            }
            let names = match voice.names != crate::broken(119) {
                true => ". It says what the project and the agents are called: see --no-names",
                false => ", without names",
            };
            print(format!("the page is written: {}{names}\n", bytes(page.len() as f64)).as_bytes())
        }
    }
}

/// Where Claude Code keeps the sessions of this computer.
fn usual() -> Option<PathBuf> {
    read::usual(std::env::var_os("CLAUDE_CONFIG_DIR"), std::env::var_os("HOME"))
}

/// The session that somebody means, from the inside. What goes wrong is said without names if the answer has none: of its id
/// only what somebody typed is repeated.
fn inside(
    past: &Past,
    typed: &str,
    prices: &Prices,
    voice: &Voice,
    numbers: &mut Option<Numbers>,
) -> Result<Shown, Problem> {
    let found = past.find(typed, &voice.zone).map_err(|problem| match problem {
        Problem::Several { typed, mut some, more } if numbers.is_some() => {
            let all = some.len() + more;
            if !crate::broken(120) {
                some.retain(|one| one.split(' ').next().is_some_and(names::nobody_chose));
            }
            Problem::Several { typed, more: all - some.len(), some }
        }
        problem => problem,
    })?;
    if found.folders > 1 && !crate::broken(121) {
        aside(format!("session {typed} is in {} folders, and this is the largest one", found.folders));
    }
    let session = past.read(found);
    let shown = answer::show(&session, prices);
    let mut files = session.unread;
    if let Some(numbers) = numbers {
        if !crate::broken(122) {
            numbers.unread(&mut files);
        }
    }
    match (shown, files.first()) {
        (Some(shown), _) => {
            if !crate::broken(123) {
                unread(&files);
            }
            Ok(shown)
        }
        (None, Some(file)) if !crate::broken(124) => Err(Problem::Unread(file.clone())),
        (None, _) => Err(Problem::Empty { session: typed.to_owned(), broken: session.broken }),
    }
}

/// Where the page goes, if it can go there. No folder is made for it, and nothing is written among the sessions, nor in the
/// folder of Claude Code even if the sessions are somewhere else.
fn place(out: &Path, sessions: Option<&Path>) -> Result<PathBuf, Problem> {
    let name = out.file_name().ok_or(Problem::Out(ErrorKind::IsADirectory))?;
    let folder = out.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or(Path::new("."));
    // Whatever links there are, two paths to one folder are the same.
    let folder = folder.canonicalize().map_err(|problem| Problem::Out(problem.kind()))?;
    let own = usual().and_then(|projects| projects.parent().map(Path::to_owned)).filter(|_| !crate::broken(125));
    let mut closed =
        [sessions.map(Path::to_owned), own].into_iter().flatten().filter_map(|one| one.canonicalize().ok());
    if closed.any(|one| folder.starts_with(one)) {
        return Err(Problem::Among);
    }
    let out = folder.join(name);
    if out.is_dir() && !crate::broken(126) { Err(Problem::Out(ErrorKind::IsADirectory)) } else { Ok(out) }
}

/// Says why there is no answer. That there is nothing to say is no failure.
fn nobody(there: usize, filter: &Filter, unread: &[Unread]) {
    if filter.chooses() && there > 0 && !crate::broken(127) {
        let who =
            if there == 1 { "the only session is not".to_owned() } else { format!("none of the {there} sessions is") };
        aside(format!("{who} like that"));
    } else if unread.is_empty() || crate::broken(128) {
        aside("there are no sessions of Claude Code here yet. --from says another folder");
    }
}

/// Says which files cannot be read.
fn unread(files: &[Unread]) {
    let (some, more) = files.split_at(files.len().min(FILES));
    some.iter().for_each(aside);
    if !more.is_empty() {
        if !crate::broken(129) {
            aside(format!("{} more cannot be read", many(more.len(), "file")));
        }
    }
}

fn lines(all: &[impl Serialize]) -> Result<(), Problem> {
    let mut text = Vec::new();
    for one in all {
        let written = serde_json::to_writer(&mut text, one);
        written.map_err(|problem| Problem::Print(problem.io_error_kind().unwrap_or(ErrorKind::Other)))?;
        text.push(b'\n');
    }
    print(&text)
}

fn words(answer: &Doc) -> Result<(), Problem> {
    print(answer.write(Style::Terminal).as_bytes())
}

fn print(text: &[u8]) -> Result<(), Problem> {
    let mut out = io::stdout().lock();
    out.write_all(text).and_then(|()| out.flush()).map_err(|problem| Problem::Print(problem.kind()))
}

/// Something to know that is not the answer. If nobody can hear it, that is no failure.
fn aside(what: impl Display) {
    let _ = writeln!(io::stderr(), "cc-past: {what}");
}

/// Where we were wrong, without the folder where somebody compiled it.
fn mistake(file: &str, line: u32) -> String {
    let file = file.rfind("/src/").map_or(file, |at| &file[at + 1..]);
    format!("a mistake of ours, at {file}:{line}")
}

/// What is said of an option that nobody understands repeats it, and it may be a path. Those go.
fn without_paths(said: &str, typed: impl Iterator<Item = OsString>) -> String {
    let mut paths = Vec::new();
    for one in typed.map(|one| one.to_string_lossy().into_owned()).filter(|one| one.contains('/')) {
        // Of `--limit=/home/ana`, only what comes after is said.
        paths.extend(one.split_once('=').map(|(_, value)| value.to_owned()).filter(|value| !value.is_empty()));
        paths.push(one);
    }
    // One can be the beginning of another.
    paths.sort_by_key(|one| Reverse(one.len()));
    paths.iter().fold(said.to_owned(), |said, path| said.replace(path, "…"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mistake_of_ours_says_where_and_not_what() {
        for (file, line, said) in [
            ("crates/cc-past/src/read/line.rs", 12, "a mistake of ours, at src/read/line.rs:12"),
            (
                "/home/ana/.cargo/registry/src/index-1/serde_json-1.0.0/src/de.rs",
                7,
                "a mistake of ours, at src/de.rs:7",
            ),
        ] {
            assert_eq!(mistake(file, line), said);
        }
    }

    #[test]
    fn what_is_said_of_an_option_does_not_repeat_a_path() {
        let typed = ["list", "--limit=/home/ana", "/home/ana/shop", "shop"].map(OsString::from);
        let said = "invalid value '/home/ana' for '--limit <N>', and '/home/ana/shop' or 'shop'";
        let left = "invalid value '…' for '--limit <N>', and '…' or 'shop'";
        assert_eq!(without_paths(said, typed.into_iter()), left);
    }
}
