//! `cc-index`: where a text or a name is, in exactly this revision of the code.

use anyhow::{Context, Result};
use cc_index::compare::{Questions, Settings, compare};
use cc_index::symbols::{Kind, Language};
use cc_index::{Answer, Filter, Index, Name, Options, Page, Source, Store, Symbol, verify};
use clap::{Args, Parser, Subcommand};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

/// One index of the code for each revision.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// The folder of the lab. The index is in its `data/index`.
    #[arg(long, global = true, value_name = "FOLDER", env = "CC_LAB_HOME")]
    lab: Option<PathBuf>,
    /// The code. The whole worktree that has this folder.
    #[arg(long, global = true, value_name = "FOLDER", default_value = ".")]
    root: PathBuf,
    /// A commit, a branch or a tag, in place of the files as they are now.
    #[arg(long, global = true, value_name = "COMMIT")]
    rev: Option<String>,
    /// The answer as JSON.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    what: What,
}

#[derive(Subcommand)]
enum What {
    /// Brings the index up to date and says what that took. The others do it too, before they answer.
    Build,
    /// The lines where an expression matches.
    Search {
        /// The expression, with the syntax of the crate `regex`. It matches inside of one line.
        pattern: String,
        /// The pattern is the text itself, and not an expression.
        #[arg(short = 'F', long)]
        literal: bool,
        /// Upper and lower case are the same.
        #[arg(short, long)]
        ignore_case: bool,
        /// Only whole words.
        #[arg(short, long)]
        word: bool,
        #[command(flatten)]
        which: Which,
    },
    /// Where something is defined.
    Symbols {
        /// Its name.
        name: String,
        /// The name is only how it begins.
        #[arg(long, conflicts_with = "regex")]
        prefix: bool,
        /// The name is an expression.
        #[arg(long)]
        regex: bool,
        /// Only these kinds of things.
        #[arg(long, value_enum)]
        kind: Vec<Kind>,
        #[command(flatten)]
        which: Which,
    },
    /// Where a name is used.
    Refs {
        /// The name.
        name: String,
        /// Where it is defined too.
        #[arg(long)]
        definitions: bool,
        /// Only these kinds of uses.
        #[arg(long, value_enum)]
        kind: Vec<Kind>,
        #[command(flatten)]
        which: Which,
    },
    /// Whether the index says the same as reading every file. If not, it ends with 1.
    Verify {
        /// More expressions to look for in both ways.
        patterns: Vec<String>,
        /// From how many files to take words and lines to look for.
        #[arg(long, default_value_t = 20)]
        sample: usize,
    },
    /// Throws away what is of no use: of folders that are gone, and what nobody has asked about for a while.
    Gc {
        /// Of what nobody has asked about in so many days.
        #[arg(long, default_value_t = 14)]
        days: u64,
    },
    /// Asks the same questions to other tools and to this index, and prints a measure for each.
    #[command(visible_alias = "probe")]
    Compare {
        /// A TOML file with the questions.
        questions: PathBuf,
        /// How many times each one is asked again.
        #[arg(long, default_value_t = 5)]
        repeats: usize,
        /// How long one question can take, and how long rust-analyzer has to read the code.
        #[arg(long, value_name = "SECONDS", default_value_t = 120)]
        limit: u64,
        /// The language server for Rust.
        #[arg(long, value_name = "PROGRAM", default_value = "rust-analyzer", num_args = 1..)]
        language_server: Vec<String>,
    },
}

#[derive(Args)]
struct Which {
    /// Only these files: a file, a folder or a glob such as `*.rs`, and with a `!` in front, all but those.
    #[arg(long, value_name = "GLOB")]
    path: Vec<String>,
    /// Only files in this language.
    #[arg(long, value_enum)]
    language: Option<Language>,
    /// How many to say.
    #[arg(long, default_value_t = 100)]
    limit: usize,
    /// How many to leave out at the beginning.
    #[arg(long, default_value_t = 0)]
    offset: usize,
}

impl Which {
    fn filter(&self) -> Result<Filter> {
        Filter::new(&self.path, self.language)
    }

    fn page(&self) -> Page {
        Page { limit: self.limit, offset: self.offset }
    }
}

fn main() -> ExitCode {
    match run(&Cli::parse()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        // Whoever was reading has had enough.
        Err(problem) if broken_pipe(&problem) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("cc-index: {problem:#}");
            ExitCode::from(2)
        }
    }
}

fn broken_pipe(problem: &anyhow::Error) -> bool {
    problem.downcast_ref::<std::io::Error>().is_some_and(|problem| problem.kind() == std::io::ErrorKind::BrokenPipe)
}

/// What it was asked. No is that something was looked for and is not there, or that something is not right.
fn run(cli: &Cli) -> Result<bool> {
    if let What::Compare { questions, repeats, limit, language_server } = &cli.what {
        return comparison(cli, questions, *repeats, *limit, language_server);
    }
    let store = Store::of(&lab_core::lab::Lab::find(cli.lab.as_deref())?)?;
    let source = match &cli.rev {
        Some(revision) => Source::Commit(cli.root.clone(), revision.clone()),
        None => Source::Folder(cli.root.clone()),
    };
    let index = Index::new(store.clone(), source);
    match &cli.what {
        What::Build => {
            let view = index.view()?;
            let built = view.built();
            if cli.json {
                print(&serde_json::json!({"revision": view.revision(), "built": built}))?;
            } else {
                say(&format!(
                    "{}\n{} files: {} new contents, {} already there, {} binary, {} too large\n{:.0} ms",
                    view.revision(),
                    built.files,
                    built.indexed,
                    built.reused,
                    built.binary,
                    built.too_large,
                    built.took_ms
                ))?;
            }
            Ok(true)
        }
        What::Search { pattern, literal, ignore_case, word, which } => {
            let options = Options { literal: *literal, ignore_case: *ignore_case, word: *word };
            let answer = index.search(pattern, &options, &which.filter()?, which.page())?;
            answered(cli, &answer, |one| format!("{}:{}:{}: {}", one.path, one.line, one.column, one.text))
        }
        What::Symbols { name, prefix, regex, kind, which } => {
            let name = match (prefix, regex) {
                (true, _) => Name::Begins(name.clone()),
                (_, true) => Name::Matches(regex::Regex::new(name).context("that is no expression")?),
                _ => Name::Is(name.clone()),
            };
            let answer = index.definitions(&name, kind, &which.filter()?, which.page())?;
            answered(cli, &answer, symbol)
        }
        What::Refs { name, definitions, kind, which } => {
            let answer = index.references(name, *definitions, kind, &which.filter()?, which.page())?;
            answered(cli, &answer, symbol)
        }
        What::Verify { patterns, sample } => {
            let more = patterns.iter().map(|pattern| (pattern.clone(), Options::default()));
            let report = index.ask(|view| {
                let mut all = verify::sample(view, *sample)?;
                all.extend(more.clone());
                verify::verify(view, &all)
            })?;
            if cli.json {
                print(&report)?;
            } else {
                say(&format!(
                    "{}\n{} files and {} patterns, that match in {} lines: {}",
                    report.revision,
                    report.files,
                    report.patterns,
                    report.lines,
                    if report.differences.is_empty() { "the same" } else { "not the same" }
                ))?;
                for difference in &report.differences {
                    say(difference)?;
                }
            }
            Ok(report.differences.is_empty())
        }
        What::Gc { days } => {
            let cleaned = store.clean(Duration::from_secs(days.saturating_mul(24 * 3600)))?;
            if cli.json {
                print(&cleaned)?;
            } else {
                say(&format!(
                    "{} folders or commits and {} pieces gone, {} pieces stay: from {} to {} bytes",
                    cleaned.lists_removed, cleaned.pieces_removed, cleaned.pieces, cleaned.bytes_before, cleaned.bytes
                ))?;
            }
            Ok(true)
        }
        What::Compare { .. } => unreachable!("it was answered above"),
    }
}

fn comparison(cli: &Cli, questions: &Path, repeats: usize, limit: u64, language_server: &[String]) -> Result<bool> {
    anyhow::ensure!(
        cli.rev.is_none(),
        "the other tools only know the files as they are now, so there is no --rev here"
    );
    let questions: Questions = lab_core::read_toml(questions)?;
    let settings = Settings {
        root: cli.root.clone(),
        repeats,
        limit: Duration::from_secs(limit),
        program: std::env::current_exe().ok(),
        language_server: language_server.to_vec(),
    };
    let watch = |line: String| eprintln!("{line}");
    compare(
        &questions,
        &settings,
        |measure| {
            let middle = |metric: &str| {
                let mut samples = measure.metrics.get(metric)?.samples.clone();
                samples.sort_by(f64::total_cmp);
                samples.get(samples.len() / 2).copied()
            };
            let text = |metric: &str, digits: usize| {
                middle(metric).map_or_else(|| "?".to_owned(), |value| format!("{value:.digits$}"))
            };
            eprintln!(
                "{:24} {:15} cold {:>9} ms  warm {:>9} ms  {:>8} tokens  precision {:>4}  recall {:>4}",
                measure.labels["question"],
                measure.labels["tool"],
                text("cold_ms", 1),
                text("warm_ms", 1),
                text("answer_tokens", 0),
                text("precision", 2),
                text("recall", 2),
            );
            Ok(measure.print()?)
        },
        watch,
    )?;
    Ok(true)
}

fn symbol(one: &Symbol) -> String {
    let inside = if one.inside.is_empty() { String::new() } else { format!(" in {}", one.inside) };
    format!("{}:{}:{}: {}{inside}: {}", one.path, one.line, one.column, one.kind.name(), one.text.trim())
}

/// Prints an answer. For people, which revision it is and how much is missing go to whoever watches.
fn answered<T: serde::Serialize>(cli: &Cli, answer: &Answer<T>, line: impl Fn(&T) -> String) -> Result<bool> {
    if cli.json {
        print(answer)?;
    } else {
        let mut out = std::io::stdout().lock();
        for one in &answer.found {
            writeln!(out, "{}", line(one))?;
        }
        out.flush()?;
        eprint!("{}: {} found", answer.revision, answer.total);
        match answer.next {
            Some(next) => eprintln!(", and the next ones come with --offset {next}"),
            None => eprintln!(),
        }
    }
    Ok(answer.total > 0)
}

fn print(value: &impl serde::Serialize) -> Result<()> {
    say(&serde_json::to_string(value)?)
}

fn say(text: &str) -> Result<()> {
    Ok(writeln!(std::io::stdout().lock(), "{text}")?)
}
