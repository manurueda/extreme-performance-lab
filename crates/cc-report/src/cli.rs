//! The commands of `cc-report`.

use crate::doc::{Doc, Style};
use crate::experiment::{DATASETS, reports};
use crate::limits::{self, Said};
use crate::page::{self, Builder, Options};
use crate::regressions::{Question, USUAL, regressions};
use crate::{compare, demo, factorial, prometheus, run, say, scoreboard, waiting};
use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand, ValueEnum};
use jiff::Timestamp;
use lab_core::lab::Lab;
use lab_core::run::Dataset;
use lab_core::{ExperimentId, RunId};
use lab_stats::Bootstrap;
use lab_store::conversation::{self, Left};
use lab_store::export::{self, Format};
use lab_store::rest::{Cache, Rest, What, rest};
use lab_store::{Raw, Store, Which};
use serde::Serialize;
use serde_json::json;
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Answers: runs, experiments, regressions, the scoreboard and the dashboard.
#[derive(Debug, Parser)]
#[command(name = "cc-report", version)]
struct Cli {
    /// The folder of the lab. Without it, the nearest one above with a `lab.toml`.
    #[arg(long, global = true, env = lab_core::lab::VARIABLE, value_name = "FOLDER")]
    lab: Option<PathBuf>,
    /// Answer in JSON, one object for each line.
    #[arg(long, global = true, conflicts_with = "markdown")]
    json: bool,
    /// Answer in Markdown, for a pull request.
    #[arg(long, global = true)]
    markdown: bool,
    #[command(subcommand)]
    command: Action,
}

/// Where the numbers come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum From {
    /// The real provider did the thinking.
    Real,
    /// Our simulated provider did.
    Simulated,
    /// Somebody made them up.
    Demo,
}

impl std::convert::From<From> for Dataset {
    fn from(from: From) -> Self {
        match from {
            From::Real => Self::Real,
            From::Simulated => Self::Simulated,
            From::Demo => Self::Demo,
        }
    }
}

#[derive(Debug, Subcommand)]
enum Action {
    /// Read what has changed in the folders of the runs into the database.
    Import {
        /// Make the database again from nothing, also if it is damaged.
        #[arg(long)]
        rebuild: bool,
    },
    /// One run: its timeline by agent, its critical path, its phases and its metrics.
    Run {
        /// Its name, the beginning of it, or `last`.
        run: String,
    },
    /// What an experiment says: the arms, the verdict, and every run.
    Experiment {
        /// Such as EXP-0001.
        id: String,
        #[command(flatten)]
        numbers: Numbers,
        /// End with 1 if no arm is to be adopted.
        #[arg(long)]
        gate: bool,
    },
    /// Two runs next to each other, or two arms written as EXP-0001/arm.
    Compare {
        /// The first one.
        a: String,
        /// The other one.
        b: String,
        /// Where the numbers come from. Two runs say it themselves.
        #[arg(long, value_enum, default_value = "real")]
        dataset: From,
        /// Another metric than the one that decides.
        #[arg(long)]
        metric: Option<String>,
    },
    /// Every arm of every experiment.
    Scoreboard {
        /// Only these. Without it, each one that has runs gets a table of its own.
        #[arg(long, value_enum)]
        dataset: Option<From>,
    },
    /// A metric over time: what got worse when a version changed, and what nobody has measured since. It ends with 1 if
    /// something got worse.
    Regressions(History),
    /// What each factor of an experiment does, and what they do together.
    Factorial {
        /// Such as EXP-0001.
        id: String,
        #[command(flatten)]
        numbers: Numbers,
        /// How many factors to look at together.
        #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u8).range(1..=4))]
        together: u8,
    },
    /// The most that a whole task could gain from each part of it, by Amdahl's law over its critical path.
    Limits {
        /// A run, or an arm written as EXP-0001/arm. EXP-0001 alone is its baseline.
        of: String,
        /// What if this phase were so many times faster, such as `build=5`. It can be said several times.
        #[arg(long, value_name = "PHASE=TIMES", value_parser = times)]
        faster: Vec<(String, f64)>,
        /// What if this part of the inference were not needed, from 0 to 1.
        #[arg(long, default_value_t = 0.0, value_name = "PART")]
        redundant: f64,
        /// Where the numbers of an arm come from. A run says it itself.
        #[arg(long, value_enum, default_value = "real")]
        dataset: From,
    },
    /// With how many agents at once the limits of an account have no more to give. A model, and no measurement.
    Capacity {
        /// A run or an arm whose calls are like these. Without it, say everything.
        of: Option<String>,
        /// For how many agents.
        #[arg(long, value_delimiter = ',', default_values_t = [1, 2, 4, 8, 16, 32, 64, 128])]
        agents: Vec<u32>,
        #[command(flatten)]
        said: Said,
        /// Where the numbers of an arm come from. A run says it itself.
        #[arg(long, value_enum, default_value = "real")]
        dataset: From,
    },
    /// What the wait for the first event is made of, for each model: reading the prompt, and the rest, with the queue of
    /// the provider in it. An estimate from many requests. It ends with 1 if it is valid for no model.
    Waiting {
        /// Runs, or arms written as EXP-0001/arm. EXP-0001 alone is all of its arms. Without any, all the runs.
        of: Vec<String>,
        /// What `cc-net probe path SERVER` printed, for the least that the network takes.
        #[arg(long, value_name = "FILE")]
        net: Option<PathBuf>,
        /// Which server, if the file has several.
        #[arg(long, requires = "net")]
        host: Option<String>,
        /// Where the requests come from. A run says it itself.
        #[arg(long, value_enum, default_value = "real")]
        dataset: From,
    },
    /// The page with all of it.
    #[command(subcommand)]
    Dashboard(Page),
    /// Write invented runs into the lab, to see what the answers look like.
    Demo {
        /// Take them out.
        #[arg(long)]
        remove: bool,
        /// With --remove, do it. Without this, it only says what would go.
        #[arg(long, requires = "remove")]
        yes: bool,
    },
    /// The latest results, for Prometheus.
    Metrics {
        /// Only one, because whoever adds them up would mix them.
        #[arg(long, value_enum, default_value = "real")]
        dataset: From,
        /// Write them there, whole or not at all, and not on the standard output.
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
    },
    /// Rows for another program: CSV for a spreadsheet, or with --json everything, one object on each line.
    Table {
        /// Of what.
        #[arg(value_enum)]
        rows: Rows,
        /// Only of this experiment.
        #[arg(long, value_name = "EXP")]
        experiment: Option<String>,
        /// Whose events: the name of a run, the beginning of it, or `last`.
        #[arg(long, required_if_eq("rows", "events"))]
        run: Option<String>,
        /// Where the numbers come from. A table has only one kind.
        #[arg(long, value_enum, default_value = "real")]
        dataset: From,
    },
    /// Delete what is older than `keep` in lab.toml says, of the runs and of all else in `data/`, and the conversations
    /// that killed runs left.
    Prune {
        /// Do it. Without this, it only says what would go.
        #[arg(long)]
        yes: bool,
    },
    /// Put away the raw results of runs, and if you name none also the logs, profiles and events of `data/`, encrypted for
    /// whoever `encrypt_to` in lab.toml says.
    Archive {
        /// Which runs. Without any, all that ended long ago enough.
        runs: Vec<String>,
        /// Only those that began more than this many days ago.
        #[arg(long, default_value_t = 0, value_name = "DAYS")]
        older_than: u32,
        /// Do it. Without this, it only says what would be put away.
        #[arg(long)]
        yes: bool,
    },
}

/// What the rows of a table are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Rows {
    /// One for each run.
    Runs,
    /// One for each number of each run.
    Metrics,
    /// One for each sample that a probe took.
    Measures,
    /// One for each event of a run.
    Events,
    /// One for each experiment of the lab.
    Experiments,
}

#[derive(Debug, Args)]
struct Numbers {
    /// Only these. Without it, each one that has runs gets an answer of its own.
    #[arg(long, value_enum)]
    dataset: Option<From>,
    /// Another metric than the one that decides. An answer about it was not promised before measuring.
    #[arg(long)]
    metric: Option<String>,
}

#[derive(Debug, Args)]
struct History {
    /// The metric.
    #[arg(long, default_value = "tvc_ms")]
    metric: String,
    /// Whose versions, such as `claude.version`, `os` or `tools.rustc`.
    #[arg(long, value_delimiter = ',', default_values = USUAL)]
    by: Vec<String>,
    /// Only of this experiment.
    #[arg(long, value_name = "EXP")]
    experiment: Option<String>,
    /// Only since this moment, such as 2026-12-01T00:00:00Z.
    #[arg(long)]
    since: Option<Timestamp>,
    /// What there is now and may not have been measured yet, such as `claude.version=2.1.360`.
    #[arg(long = "now", value_name = "NAME=VERSION", value_parser = pair)]
    now: Vec<(String, String)>,
    /// How much worse it has to be for us to say it: 0.05 is 5%.
    #[arg(long, default_value_t = 0.05)]
    margin: f64,
    /// Where the numbers come from.
    #[arg(long, value_enum, default_value = "real")]
    dataset: From,
}

#[derive(Debug, Subcommand)]
enum Page {
    /// Serve it on 127.0.0.1 until Ctrl-C. It says what is new while runs go on, and only reads.
    Serve {
        /// The port. With 0, any that is free.
        #[arg(long, default_value_t = Options::default().port)]
        port: u16,
    },
    /// Write it as one file that opens by itself.
    Export {
        /// Where.
        file: PathBuf,
        /// Of how many runs of each dataset it has the timeline: the newest ones.
        #[arg(long, default_value_t = 30, value_name = "RUNS")]
        timelines: usize,
    },
}

fn pair(text: &str) -> Result<(String, String), String> {
    let (name, version) = text.split_once('=').ok_or("it is a name, an equals sign and a version")?;
    Ok((name.to_owned(), version.to_owned()))
}

fn times(text: &str) -> Result<(String, f64), String> {
    let (phase, times) = text.split_once('=').ok_or("it is a phase, an equals sign and how many times")?;
    let times = times.trim_end_matches('x').parse::<f64>().map_err(|problem| problem.to_string())?;
    if times.is_finite() && times > 0.0 { Ok((phase.to_owned(), times)) } else { Err("it is more than 0".to_owned()) }
}

/// Does what the arguments say. 0: done. 1: done, and the answer is no. 2: it could not. 130: somebody pressed Ctrl-C.
pub fn main() -> ExitCode {
    match answer(Cli::parse()) {
        Ok(code) => ExitCode::from(code),
        // Whoever was reading has enough.
        Err(problem) if closed(&problem) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("cc-report: {problem:#}");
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

/// How to answer.
#[derive(Clone, Copy)]
struct Voice {
    json: bool,
    style: Style,
}

impl Voice {
    fn say(self, value: &impl Serialize, doc: impl FnOnce() -> Doc) -> Result<()> {
        let mut out = io::stdout().lock();
        if self.json {
            let mut line = serde_json::to_vec(value)?;
            line.push(b'\n');
            out.write_all(&line)?;
        } else {
            writeln!(out, "{}", doc().write(self.style))?;
        }
        out.flush()?;
        Ok(())
    }
}

/// The database with everything that is in the folders. What could not be read is said, and does not stop the rest.
fn open(lab: &Lab) -> Result<Store> {
    let mut store = Store::open(lab)?;
    for (path, why) in store.import_all()?.problems {
        eprintln!("cc-report: {}: {why}", path.display());
    }
    Ok(store)
}

fn datasets(said: Option<From>) -> Vec<Dataset> {
    said.map_or_else(|| DATASETS.to_vec(), |one| vec![one.into()])
}

fn answer(cli: Cli) -> Result<u8> {
    let lab = Lab::find(cli.lab.as_deref())?;
    let voice = Voice { json: cli.json, style: if cli.markdown { Style::Markdown } else { Style::Terminal } };
    let bootstrap = Bootstrap::default();
    match cli.command {
        Action::Import { rebuild } => import(&lab, rebuild, voice),
        Action::Run { run } => {
            let store = open(&lab)?;
            let report = match run::find(&store, &run) {
                Ok(id) => run::report(&store, &id, run::PIECES)?,
                // It may go on, and then only its folder knows it.
                Err(problem) => {
                    let live = run::Live::look(&lab, Vec::new(), Timestamp::now())?;
                    let found = live.iter().find(|one| one.run().as_str() == run);
                    found.map(|one| one.report(&store, run::PIECES)).ok_or(problem)?
                }
            };
            voice.say(&report, || report.doc())?;
            Ok(0)
        }
        Action::Experiment { id, numbers, gate } => {
            let store = open(&lab)?;
            let id = ExperimentId::from(id);
            let all = reports(&store, &id, &datasets(numbers.dataset), numbers.metric.as_deref(), &bootstrap)?;
            if all.is_empty() {
                bail!("`{id}` is not in the lab, and no run is of it");
            }
            for report in &all {
                voice.say(report, || report.doc())?;
            }
            Ok(u8::from(gate && !all.iter().any(|report| report.adopts())))
        }
        Action::Compare { a, b, dataset, metric } => {
            let store = open(&lab)?;
            let found = compare::compare(&store, &a, &b, dataset.into(), metric.as_deref(), &bootstrap)?;
            voice.say(&found, || found.doc())?;
            Ok(0)
        }
        Action::Scoreboard { dataset } => {
            let store = open(&lab)?;
            let mut said = false;
            for one in datasets(dataset) {
                let (reports, alone) = scoreboard::experiments(&store, one, &bootstrap)?;
                if reports.is_empty() && alone == 0 && dataset.is_none() {
                    continue;
                }
                let board = scoreboard::scoreboard(one, &reports, alone);
                voice.say(&board, || board.doc())?;
                said = true;
            }
            if !said {
                eprintln!("cc-report: there are no runs yet. `cc-report demo` writes invented ones");
            }
            Ok(0)
        }
        Action::Regressions(history) => {
            let store = open(&lab)?;
            let question = Question {
                dataset: history.dataset.into(),
                metric: history.metric,
                by: history.by,
                experiment: history.experiment.map(ExperimentId::from),
                since: history.since,
                now: history.now.into_iter().collect(),
                margin: history.margin,
            };
            let found = regressions(&store, &question, &bootstrap)?;
            voice.say(&found, || found.doc())?;
            Ok(u8::from(found.worse()))
        }
        Action::Factorial { id, numbers, together } => {
            let store = open(&lab)?;
            let id = ExperimentId::from(id);
            let mut chosen = datasets(numbers.dataset);
            if numbers.dataset.is_none() {
                let has = |one: &Dataset| Ok(!store.runs(&Which::of(*one).experiment(id.clone()))?.is_empty());
                let with: Result<Vec<bool>> = chosen.iter().map(has).collect();
                let with = with?;
                let mut keep = with.iter();
                chosen.retain(|_| keep.next().copied().unwrap_or(false));
            }
            if chosen.is_empty() {
                chosen.push(Dataset::Real);
            }
            for dataset in chosen {
                let metric = numbers.metric.as_deref();
                let found = factorial::factorial(&store, &id, dataset, metric, usize::from(together), &bootstrap)?;
                voice.say(&found, || found.doc())?;
            }
            Ok(0)
        }
        Action::Limits { of, faster, redundant, dataset } => {
            let found = limits::gains(&open(&lab)?, &of, dataset.into(), &faster, redundant)?;
            voice.say(&found, || found.doc())?;
            Ok(0)
        }
        Action::Capacity { of, agents, said, dataset } => {
            let store = of.as_ref().map(|_| open(&lab)).transpose()?;
            let from = store.as_ref().zip(of.as_deref()).map(|(store, of)| (store, of, Dataset::from(dataset)));
            let found = limits::room(from, said, &agents)?;
            voice.say(&found, || found.doc())?;
            Ok(0)
        }
        Action::Waiting { of, net, host, dataset } => {
            let floor = net.map(|file| waiting::floor(&file, host.as_deref(), &bootstrap)).transpose()?;
            let found = waiting::waits(&open(&lab)?, &of, dataset.into(), floor, &bootstrap)?;
            voice.say(&found, || found.doc())?;
            Ok(u8::from(!found.valid()))
        }
        Action::Dashboard(Page::Serve { port }) => serve(&lab, port, voice),
        Action::Dashboard(Page::Export { file, timelines }) => {
            let data = Builder::new(&lab, bootstrap)?.whole(Timestamp::now(), timelines)?;
            let html = page::html(&data)?;
            lab_core::jsonl::replace(&file, html.as_bytes())?;
            let said = json!({ "file": &file, "bytes": html.len(), "timelines": data.timelines.len() });
            voice.say(&said, || {
                let mut doc = Doc::new();
                let (runs, bytes) = (data.timelines.len(), say::number("bytes", html.len() as f64));
                doc.text(format!("{}: {bytes}, with the timeline of {runs} runs", file.display()));
                doc
            })?;
            Ok(0)
        }
        Action::Demo { remove, yes } => {
            let runs = match (remove, yes) {
                (false, _) => demo::write(&lab)?,
                (true, true) => demo::remove(&lab)?,
                (true, false) => demo::there(&lab)?,
            };
            open(&lab)?;
            let did = match (remove, yes) {
                (false, _) => "written",
                (true, true) => "deleted",
                (true, false) => "would go",
            };
            voice.say(&json!({ "did": did, "dataset": Dataset::Demo, "runs": &runs }), || {
                let mut doc = Doc::new();
                doc.warning(say::warning(Dataset::Demo).unwrap_or_default());
                doc.text(format!("{} invented runs {did} in {}", runs.len(), lab.runs().display()));
                if did == "written" {
                    doc.list(vec![
                        "cc-report scoreboard".into(),
                        format!("cc-report experiment {}", demo::EXPERIMENT),
                        format!("cc-report run {}breakdown", demo::PREFIX),
                        "cc-report dashboard serve".into(),
                        "cc-report demo --remove --yes".into(),
                    ]);
                } else if did == "would go" && !runs.is_empty() {
                    doc.text("Nothing was deleted: add --yes for that.");
                }
                doc
            })?;
            Ok(0)
        }
        Action::Metrics { dataset, out } => {
            let store = open(&lab)?;
            let dataset = Dataset::from(dataset);
            let runs = store.runs(&Which::of(dataset))?;
            let (reports, _) = scoreboard::experiments(&store, dataset, &bootstrap)?;
            let text = prometheus::metrics(dataset, &runs, &reports);
            match out {
                Some(file) => lab_core::jsonl::replace(&file, text.as_bytes())?,
                None => io::stdout().lock().write_all(text.as_bytes())?,
            }
            Ok(0)
        }
        Action::Table { rows, experiment, run, dataset } => {
            let store = open(&lab)?;
            let mut which = Which::of(dataset.into());
            if let Some(id) = &experiment {
                which = which.experiment(id.as_str());
            }
            let format = if voice.json { Format::JsonLines } else { Format::Csv };
            let mut out = io::BufWriter::new(io::stdout().lock());
            match rows {
                Rows::Runs => export::write(format, &store.runs(&which)?, &mut out),
                Rows::Metrics => export::write(format, &store.metrics(&which)?, &mut out),
                Rows::Measures => export::write(format, &store.measures(&which, None)?, &mut out),
                Rows::Events => {
                    let run = run::find(&store, &run.unwrap_or_default())?;
                    export::write(format, &store.events(&run)?, &mut out)
                }
                Rows::Experiments => {
                    let mut all = store.experiments()?;
                    all.retain(|one| experiment.as_ref().is_none_or(|id| one.id.as_str() == id));
                    export::write(format, &all, &mut out)
                }
            }?;
            Ok(0)
        }
        Action::Prune { yes } => prune(&lab, yes, voice),
        Action::Archive { runs, older_than, yes } => archive(&lab, &runs, older_than, yes, voice),
    }
}

fn import(lab: &Lab, rebuild: bool, voice: Voice) -> Result<u8> {
    let all = if rebuild { Store::rebuild(lab)?.1 } else { Store::open(lab)?.import_all()? };
    let problems: Vec<_> = all.problems.iter().map(|(path, why)| json!({ "path": path, "why": why })).collect();
    let said = json!({
        "new": all.new, "again": all.again, "same": all.same, "forgotten": all.forgotten,
        "unfinished": all.unfinished, "experiments": all.experiments, "problems": problems,
    });
    voice.say(&said, || {
        let mut doc = Doc::new();
        doc.list(vec![
            format!("{} new runs", all.new),
            format!("{} runs read again, because their files had changed", all.again),
            format!("{} runs as they were", all.same),
            format!("{} runs forgotten, because their folder is gone", all.forgotten),
            format!("{} folders without a record: they go on, or nobody ended them", all.unfinished),
            format!("{} experiments", all.experiments),
        ]);
        doc.list(all.problems.iter().map(|(path, why)| format!("not read: {}: {why}", path.display())).collect());
        doc
    })?;
    Ok(u8::from(!all.problems.is_empty()))
}

fn serve(lab: &Lab, port: u16, voice: Voice) -> Result<u8> {
    let engine = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
    engine.block_on(async {
        // Before anything listens: who presses Ctrl-C early means it too.
        use tokio::signal::unix::{SignalKind, signal};
        let (mut pressed, mut ended) = (signal(SignalKind::interrupt())?, signal(SignalKind::terminate())?);
        let dashboard = page::serve(lab, Options { port, ..Options::default() }).await?;
        let address = format!("http://{}/", dashboard.address());
        voice.say(&json!({ "url": &address }), || {
            let mut doc = Doc::new();
            doc.text(address.clone());
            doc
        })?;
        eprintln!("cc-report: only this computer can open it. Ctrl-C ends it");
        tokio::select! {
            _ = pressed.recv() => Ok(130),
            _ = ended.recv() => Ok(143),
        }
    })
}

fn prune(lab: &Lab, yes: bool, voice: Voice) -> Result<u8> {
    let mut store = open(lab)?;
    let plan = store.overdue(Timestamp::now())?;
    let goes: Vec<_> = plan
        .goes
        .iter()
        .map(|one| json!({ "run": one.run, "whole": one.whole, "files": one.files, "bytes": one.bytes, "days": one.days }))
        .collect();
    let stays: Vec<_> = plan.stays.iter().map(|(path, why)| json!({ "path": path, "why": why })).collect();
    let deleted = if yes { Some(store.delete(&plan)?) } else { None };
    let rest = rest(lab, What::Delete, yes, Timestamp::now())?;
    // Whoever runs an experiment now needs what it has written, and it sends that away itself.
    let alone = lab.alone()?;
    let left = match (&alone, yes) {
        (None, _) => Left::default(),
        (Some(_), true) => conversation::sweep(lab)?,
        (Some(_), false) => conversation::left(lab)?,
    };
    let busy = alone.is_none();
    drop(alone);
    let said = json!({
        "conversation": { "somebody_runs": busy, "sent_away": yes && !busy, "left": left },
        "goes": goes, "stays": stays, "bytes": plan.bytes(), "rest": rest,
        "deleted": deleted.as_ref().map(|one| json!({
            "files": one.files, "bytes": one.bytes, "changed": one.changed,
        })),
    });
    voice.say(&said, || {
        let mut doc = Doc::new();
        let keep = &lab.config.keep;
        if busy {
            doc.text("Somebody runs an experiment here, so nobody looked for conversations that a killed run left.");
        } else if !left.is_empty() {
            let (files, folders) = (say::many(left.files(), "file"), say::many(left.scratches.len(), "folder"));
            let did = match (yes, lab.config.encrypt_to.is_empty()) {
                (false, _) => "would go with --yes",
                (true, true) => "were deleted",
                (true, false) => "went: the files are encrypted now, and the folders were deleted",
            };
            doc.text(format!(
                "Runs that were killed left {files} with the conversation and {folders} outside of the lab. They {did}."
            ));
            doc.list(left.runs.iter().map(|(run, files)| format!("{run}: {}", list(files.keys()))).collect());
            doc.list(left.scratches.iter().map(|one| one.display().to_string()).collect());
            doc.list(left.problems.clone());
        }
        doc.text(format!("Raw results are kept for {} days, and records for {}.", keep.raw_days, keep.runs_days));
        doc.list(plan.goes.iter().map(ToString::to_string).collect());
        doc.list(plan.stays.iter().map(|(path, why)| format!("it stays: {}: {why}", path.display())).collect());
        match &deleted {
            Some(done) => {
                doc.text(format!("Deleted {} files, {}.", done.files, say::number("bytes", done.bytes as f64)));
                let changed = done.changed.iter().map(|run| format!("{run} has changed meanwhile, and stays"));
                doc.list(changed.collect());
            }
            None if plan.goes.is_empty() => {
                doc.text("Nothing is older than that.");
            }
            None => {
                let bytes = say::number("bytes", plan.bytes() as f64);
                doc.text(format!("Nothing was deleted. With --yes, {bytes} would go."));
            }
        }
        say_rest(&mut doc, &rest, if yes { "went" } else { "would go with --yes" });
        if !rest.caches.is_empty() {
            doc.text("What can be made again stays until somebody makes room:");
            let line = |one: &Cache| {
                format!("{}: {}: {}", one.path.display(), say::number("bytes", one.bytes as f64), one.how)
            };
            doc.list(rest.caches.iter().map(line).collect());
        }
        doc
    })?;
    Ok(u8::from(yes && !(left.problems.is_empty() && rest.failed.is_empty())))
}

/// What there is apart from the runs.
fn say_rest(doc: &mut Doc, rest: &Rest, did: &str) {
    let Rest { goes, stays, failed, .. } = rest;
    if !goes.is_empty() {
        let bytes = say::number("bytes", goes.iter().map(|one| one.bytes).sum::<u64>() as f64);
        doc.text(format!("Apart from the runs, this {did}, {bytes}:"));
        doc.list(goes.iter().map(ToString::to_string).collect());
    }
    doc.list(stays.iter().map(|(path, why)| format!("it stays: {}: {why}", path.display())).collect());
    doc.list(failed.iter().map(|(path, why)| format!("{} FAILED: {why}", path.display())).collect());
}

fn archive(lab: &Lab, said: &[String], older_than: u32, yes: bool, voice: Voice) -> Result<u8> {
    let mut store = open(lab)?;
    let now = Timestamp::now();
    let mut chosen: Vec<RunId> = Vec::new();
    if said.is_empty() {
        for dataset in DATASETS {
            chosen.extend(store.runs(&Which::of(dataset))?.into_iter().map(|run| run.run_id));
        }
    } else {
        for one in said {
            chosen.push(run::find(&store, one)?);
        }
    }
    let mut goes = Vec::new();
    for id in chosen {
        let days = now.duration_since(store.run(&id)?.started.utc).as_secs().div_euclid(24 * 3600);
        let (raw, _) = store.state(&id)?;
        if raw == Raw::Here && days >= i64::from(older_than) && !goes.contains(&id) {
            goes.push(id);
        } else if !said.is_empty() {
            eprintln!("cc-report: {id} is left as it is: its events are not here, or it is too new");
        }
    }
    // Whoever runs an experiment still reads what is there.
    let alone = if said.is_empty() { lab.alone()? } else { None };
    let look = |yes| match &alone {
        Some(_) => rest(lab, What::Encrypt(older_than), yes, now),
        None => Ok(Rest::default()),
    };
    let mut others = look(false)?;
    if lab.config.encrypt_to.is_empty() && !(goes.is_empty() && others.goes.is_empty()) {
        bail!("nobody could open it again: `encrypt_to` in {} says for whom", lab.root().join("lab.toml").display());
    }
    let mut done = BTreeMap::new();
    let mut failed = BTreeMap::new();
    if yes {
        for id in &goes {
            match store.put_away(id) {
                Ok(away) => _ = done.insert(id.clone(), away),
                Err(problem) => _ = failed.insert(id.clone(), problem.to_string()),
            }
        }
        others = look(true)?;
    }
    let each: Vec<_> =
        done.iter().map(|(run, away)| json!({ "run": run, "files": away.files, "bytes": away.bytes })).collect();
    voice.say(
        &json!({ "goes": goes, "encrypt_to": lab.config.encrypt_to, "done": each, "failed": failed, "rest": others }),
        || {
            let mut doc = Doc::new();
            if said.is_empty() && alone.is_none() {
                doc.text("Somebody runs an experiment here, so nobody looked at what is there apart from the runs.");
            }
            if goes.is_empty() && !others.goes.is_empty() {
                doc.text("No run has anything to put away.");
            } else if goes.is_empty() {
                doc.text("There is nothing to put away.");
            } else if yes {
                doc.list(done.iter().map(|(run, away)| format!("{run}: {}", files(&away.files))).collect());
                doc.list(failed.iter().map(|(run, why)| format!("{run} FAILED: {why}")).collect());
            } else {
                doc.text(format!("The raw results of these {} runs would be encrypted, for:", goes.len()));
                doc.list(lab.config.encrypt_to.clone());
                doc.list(goes.iter().map(ToString::to_string).collect());
            }
            say_rest(&mut doc, &others, if yes { "is encrypted now" } else { "would be encrypted" });
            if !yes && !(goes.is_empty() && others.goes.is_empty()) {
                doc.text("Nothing was changed: add --yes for that.");
            }
            doc
        },
    )?;
    if !failed.is_empty() || !others.failed.is_empty() {
        let (runs, others) = (say::many(failed.len(), "run"), say::many(others.failed.len(), "other thing"));
        return Err(anyhow::anyhow!("{runs} and {others} could not be put away")).context("archive");
    }
    Ok(0)
}

fn list<'a>(all: impl Iterator<Item = &'a String>) -> String {
    all.map(String::as_str).collect::<Vec<_>>().join(", ")
}

fn files(all: &[PathBuf]) -> String {
    all.iter().map(|one| Path::display(one).to_string()).collect::<Vec<_>>().join(", ")
}
