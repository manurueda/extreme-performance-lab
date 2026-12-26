//! The commands of `cc-lab`.

use crate::evidence::{self, Choice};
use crate::ledger::{Comparison, Life, Stand, Step, same_person};
use crate::register::{self, Checked, New, Register, Registered};
use crate::status::{Is, Known};
use crate::touches::{self, Homes, Touches};
use crate::{Refused, adopt, card, change, doctor, init, person, siblings, stale, status, unseen};
use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use lab_core::ExperimentId;
use lab_core::experiment::{Level, Line};
use lab_core::folder::Folder;
use lab_core::incident::{self, About, Incident};
use lab_core::lab::Lab;
use serde::Serialize;
use serde_json::json;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

/// The door of the lab: what we want to know, what came out, and what a person decided.
///
/// Any other word starts the program of the lab with that name: `cc-lab bench run EXP-0001` is `cc-bench run EXP-0001`.
#[derive(Debug, Parser)]
#[command(name = "cc-lab", version)]
struct Cli {
    /// The folder of the lab. Without it, the nearest one above with a `lab.toml`.
    #[arg(long, global = true, env = lab_core::lab::VARIABLE, value_name = "FOLDER")]
    lab: Option<PathBuf>,
    /// Answer in JSON, one object for each line.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Action,
}

#[derive(Debug, Subcommand)]
enum Action {
    /// Make a lab ready to work in a folder: suites, experiments, tasks, and what the models cost. What is there already
    /// stays as it is.
    Init {
        /// Where.
        folder: PathBuf,
        /// The repository of the lab, with its suites, experiments and tasks. Without it, the one where this program
        /// or the working directory is.
        #[arg(long, value_name = "FOLDER")]
        from: Option<PathBuf>,
        /// Leave the tasks in the repository, and write in `lab.toml` where they are.
        #[arg(long)]
        refer: bool,
    },
    /// What is there and what is missing for each line of research. It changes nothing.
    Doctor,
    /// The experiments: all of them, what to do next, a new one.
    #[command(visible_alias = "exp")]
    Experiments {
        #[command(subcommand)]
        what: Option<Experiments>,
    },
    /// Fix what an experiment wants to know and what would convince you. Only runs from after this count.
    Propose {
        /// Which experiment.
        id: String,
        #[command(flatten)]
        who: Who,
    },
    /// Write down the runs of the baseline.
    Baseline {
        /// Which experiment.
        id: String,
        #[command(flatten)]
        choice: Choice,
        #[command(flatten)]
        who: Who,
    },
    /// Compare a candidate with the baseline, and write down what comes out, whatever it is.
    Measured {
        /// Which experiment.
        id: String,
        /// Which candidate, if there are several.
        #[arg(long)]
        arm: Option<String>,
        #[command(flatten)]
        choice: Choice,
        #[command(flatten)]
        who: Who,
    },
    /// Write down that somebody else, or another computer, did the same with other runs.
    Reproduced {
        /// Which experiment.
        id: String,
        #[command(flatten)]
        choice: Choice,
        #[command(flatten)]
        who: Who,
    },
    /// Make the change set of an experiment, from a folder with the files as they should be.
    Change {
        /// Which experiment.
        id: String,
        #[command(flatten)]
        make: change::Make,
    },
    /// Say yes. Only a person in `approvers`, at a terminal.
    Approve {
        /// Which experiment.
        id: String,
        /// Where it would be adopted, to see the changes against what is there.
        #[arg(long, value_name = "FOLDER")]
        target: Option<PathBuf>,
        /// Your name, as it is in `approvers`.
        #[arg(long)]
        by: String,
        /// Something to add.
        #[arg(long, default_value = "")]
        note: String,
    },
    /// Say no, for good. Only a person in `approvers`, at a terminal. It is kept, with its reason.
    Reject {
        /// Which experiment.
        id: String,
        /// Your name, as it is in `approvers`.
        #[arg(long)]
        by: String,
        /// Why. Whoever has the same idea in a year will read it.
        #[arg(long)]
        why: String,
    },
    /// Put the approved change in place, all of it or nothing, after showing it and asking at a terminal.
    Adopt {
        /// Which experiment.
        id: String,
        /// The folder that changes, such as `~/.claude`.
        #[arg(long, value_name = "FOLDER")]
        target: PathBuf,
        /// Who does it. Without it, whoever approved it.
        #[arg(long)]
        by: Option<String>,
    },
    /// Bring back what there was.
    Rollback {
        /// Which experiment.
        id: String,
        /// Why.
        #[arg(long)]
        why: String,
        /// Also if somebody has changed the files since. What is there now is kept.
        #[arg(long)]
        force: bool,
        /// Do not ask.
        #[arg(long)]
        yes: bool,
        /// Who does it. Without it, whoever adopted it.
        #[arg(long)]
        by: Option<String>,
    },
    /// The phases of the programme, and what each one needs to be finished.
    Status,
    /// Which baselines have to be measured again, because something has changed since.
    Stale {
        /// Those of rejected experiments too.
        #[arg(long)]
        all: bool,
        /// How the computer is now, as `cc-host --json environment` says it. Without it, we ask.
        #[arg(long, value_name = "FILE")]
        environment: Option<PathBuf>,
    },
    /// When something was wrong with the service, the network or the machine. `cc-report` says which runs were in one.
    Incident {
        #[command(subcommand)]
        what: Incidents,
    },
    /// One experiment whole, as a page in Markdown.
    Record {
        /// Which experiment.
        id: String,
        /// Show the changes against what is in this folder now.
        #[arg(long, value_name = "FOLDER")]
        target: Option<PathBuf>,
        /// Write it in this file.
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
    },
    #[command(external_subcommand)]
    Sibling(Vec<OsString>),
}

#[derive(Debug, Args)]
struct Who {
    /// Who does it. Without it, the owner of the experiment.
    #[arg(long)]
    by: Option<String>,
    /// Something to add.
    #[arg(long, default_value = "")]
    note: String,
}

#[derive(Debug, Subcommand)]
enum Experiments {
    /// All of them, by their id.
    List(Filter),
    /// Those that nobody has decided about, by how much each could take off the time to verified completion.
    Backlog(Filter),
    /// Write a new one, with the next number.
    New(New),
    /// What it says and everything that happened to it.
    Show {
        /// Which experiment.
        id: String,
    },
    /// Whether they can run, and whether what is written about them can be trusted.
    Check {
        /// Which ones. Without any, all of them.
        ids: Vec<String>,
    },
}

#[derive(Debug, Subcommand)]
enum Incidents {
    /// Write one down in `incidents.toml`.
    Add {
        /// Since when: `2026-12-24T10:00:00Z`, or `2026-12-24 10:00` on the clock of this computer, or `now`.
        #[arg(long, value_name = "WHEN", value_parser = when)]
        from: Timestamp,
        /// Until when.
        #[arg(long, value_name = "WHEN", value_parser = when)]
        to: Timestamp,
        /// What was wrong: `service`, `network` or `machine`.
        #[arg(long, default_value = "service", value_parser = parse::<About>)]
        about: About,
        /// What happened, in one line.
        what: String,
    },
    /// All of them, by when they began.
    List,
}

#[derive(Debug, Default, Args)]
struct Filter {
    /// Only of this line of research.
    #[arg(long, value_parser = parse::<Line>)]
    line: Option<Line>,
    /// Only those that have come this far: `written`, `proposed`, `measured`, `rejected`…
    #[arg(long, value_name = "STATE")]
    state: Option<String>,
    /// Only those that say this, in the experiment or in what was decided.
    #[arg(long, value_name = "TEXT")]
    find: Option<String>,
}

fn parse<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, String> {
    serde_json::from_value(text.into()).map_err(|problem| problem.to_string())
}

/// A moment, as a person says it.
fn when(text: &str) -> Result<Timestamp, String> {
    if text == "now" {
        return Ok(Timestamp::now());
    }
    if let Ok(at) = text.parse() {
        return Ok(at);
    }
    let how =
        "it is a day and a time, such as 2026-12-24T10:00:00Z, or `2026-12-24 10:00` on the clock of this computer";
    // A day alone could be its beginning or its end.
    let here = text.parse::<DateTime>().ok().filter(|_| text.contains(':')).ok_or(how)?;
    TimeZone::system().to_timestamp(here).map_err(|problem| problem.to_string())
}

/// Does what the arguments say. 0: done. 1: done, and the answer is no. 2: it could not.
pub fn main() -> ExitCode {
    let cli = Cli::parse();
    let json = cli.json;
    match run(cli) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        // Whoever was reading has enough.
        Err(problem) if closed(&problem) => ExitCode::SUCCESS,
        Err(problem) => match problem.downcast_ref::<Refused>() {
            Some(refused) => {
                if json {
                    let _ = line(refused);
                } else {
                    eprintln!("cc-lab: {refused}");
                }
                ExitCode::from(1)
            }
            None => {
                eprintln!("cc-lab: {problem:#}");
                ExitCode::from(2)
            }
        },
    }
}

fn closed(problem: &anyhow::Error) -> bool {
    problem.chain().any(|cause| {
        cause.downcast_ref::<io::Error>().is_some_and(|problem| problem.kind() == io::ErrorKind::BrokenPipe)
    })
}

/// One line of JSON on standard output.
fn line(value: &impl Serialize) -> Result<()> {
    let mut text = serde_json::to_vec(value)?;
    text.push(b'\n');
    Ok(io::stdout().lock().write_all(&text)?)
}

fn print(text: &str) -> Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(text.as_bytes())?;
    if !text.ends_with('\n') {
        out.write_all(b"\n")?;
    }
    Ok(out.flush()?)
}

fn run(cli: Cli) -> Result<bool> {
    let json = cli.json;
    let lab = match &cli.command {
        Action::Sibling(words) => {
            siblings::become_it(words, cli.lab.as_deref(), json)?;
            return Ok(true);
        }
        Action::Init { folder, from, refer } => return make(folder, from.as_deref(), *refer, json),
        _ => Lab::find(cli.lab.as_deref())?,
    };
    match cli.command {
        Action::Sibling(_) | Action::Init { .. } => Ok(true),
        Action::Doctor => look(&lab, json),
        Action::Incident { what } => incidents(&lab, what, json),
        Action::Experiments { what } => experiments(&lab, what.unwrap_or(Experiments::List(Filter::default())), json),
        Action::Propose { id, who } => propose(&lab, &id, &who, json),
        Action::Baseline { id, choice, who } => {
            let (one, mut life) = open(&lab, &id)?;
            ready(&life, &one, "baseline")?;
            let step = evidence::baseline(&lab, &one, &life, &choice)?;
            write_down(&lab, &one, &mut life, step, &who, json)
        }
        Action::Measured { id, arm, choice, who } => {
            let (one, mut life) = open(&lab, &id)?;
            ready(&life, &one, "measured")?;
            let found = evidence::measured(&lab, &one, &life, &choice, arm.as_deref())?;
            told(&found, json)?;
            write_down(&lab, &one, &mut life, Step::Measured(found), &who, json)
        }
        Action::Reproduced { id, choice, who } => {
            let (one, mut life) = open(&lab, &id)?;
            ready(&life, &one, "reproduced")?;
            let found = evidence::reproduced(&lab, &one, &life, &choice)?;
            told(&found, json)?;
            write_down(&lab, &one, &mut life, Step::Reproduced(found), &who, json)
        }
        Action::Change { id, make } => {
            let (one, life) = open(&lab, &id)?;
            if life.stand() == Stand::Adopted {
                bail!("{id} is adopted: its change set has to stay as it is to go back");
            }
            let set = change::make(&lab, &one.experiment.id, &make)?;
            let text = change::show(&set.against(&Folder::open(&make.target)?)?);
            if json {
                line(&json!({ "folder": set.folder, "sha256": set.sha256, "files": set.files }))?;
            } else {
                print(&format!("{text}\n{} files, in {}", set.files.len(), set.folder.display()))?;
            }
            Ok(true)
        }
        Action::Approve { id, target, by, note } => approve(&lab, &id, target, &by, &note, json),
        Action::Reject { id, by, why } => reject(&lab, &id, &by, &why, json),
        Action::Adopt { id, target, by } => {
            let (one, mut life) = open(&lab, &id)?;
            let approved = life.last_of(|step| matches!(step, Step::Approved { .. })).map(|entry| entry.by.clone());
            let by = by.or(approved).unwrap_or_default();
            let real = adopt::adopt(&lab, &one, &mut life, &target, &by, &tell, &person::asks_for)?;
            if json {
                line(&json!({ "adopted": id, "target": real }))?;
            } else {
                print(&format!(
                    "{id} is in place in {}.\nTo go back: cc-lab rollback {id} --why \"…\"\n{}",
                    real.display(),
                    into_git(&id)
                ))?;
            }
            Ok(true)
        }
        Action::Rollback { id, why, force, yes, by } => {
            let register = Register::read(&lab)?;
            let known = ExperimentId::from(id.as_str());
            anyhow::ensure!(register::good_id(&id), "there is no experiment `{id}`");
            let mut life = Life::read(&lab, &known)?;
            let by = by.or_else(|| life.entries.last().map(|entry| entry.by.clone())).unwrap_or_default();
            let asks: adopt::Asks<'_> = if yes { &|_| Ok(()) } else { &person::asks_for };
            let one = register.all.get(&known);
            let back = adopt::rollback(&lab, &known, one, &mut life, &why, &by, force, &tell, asks)?;
            if json {
                line(&back)?;
            } else {
                let kept = back.kept.iter().map(|path| format!("What was there is in {}\n", path.display()));
                let kept: String = kept.collect();
                print(&format!("{} is as it was before {id}.\n{kept}{}", back.target.display(), into_git(&id)))?;
            }
            Ok(true)
        }
        Action::Status => phases(&lab, json),
        Action::Stale { all, environment } => old(&lab, all, environment, json),
        Action::Record { id, target, out } => {
            let (one, life) = open(&lab, &id)?;
            let page = card::card(&lab, &one, &life, target.as_deref())?;
            match out {
                Some(path) => {
                    std::fs::write(&path, page).with_context(|| path.display().to_string())?;
                    if json { line(&json!({ "file": path }))? } else { print(&path.display().to_string())? }
                }
                None if json => line(&json!({ "experiment": id, "markdown": page }))?,
                None => print(&page)?,
            }
            Ok(true)
        }
    }
}

fn into_git(id: &str) -> String {
    format!("It is written in decisions/{id}/. Commit it, for others to review.")
}

fn open(lab: &Lab, id: &str) -> Result<(Registered, Life)> {
    let one = Register::read(lab)?.get(id)?.clone();
    let life = Life::read(lab, &one.experiment.id)?;
    Ok((one, life))
}

/// Before reading hundreds of runs: whether there is something to write down at all.
fn ready(life: &Life, one: &Registered, what: &str) -> Result<()> {
    let id = &one.experiment.id;
    let probe = Step::Baseline {
        evidence: crate::ledger::Evidence {
            dataset: lab_core::run::Dataset::Real,
            hosts: Default::default(),
            environment: Default::default(),
            runs: Vec::new(),
            blocks: 0,
            began: None,
            user_folders: None,
            critical: None,
            notes: Vec::new(),
        },
    };
    let mut missing = life.missing_for(&probe, &one.experiment.owner, id, &one.fixed);
    let has = |kind: fn(&Step) -> bool| life.last_of(kind).is_some();
    if missing.is_empty() && what != "baseline" && !has(|step| matches!(step, Step::Baseline { .. })) {
        missing.push(format!("it has no baseline: `cc-lab baseline {id}`"));
    }
    if missing.is_empty() && what == "reproduced" && !has(|step| matches!(step, Step::Measured(_))) {
        missing.push(format!("there is nothing to reproduce: `cc-lab measured {id}`"));
    }
    Ok(Refused::unless_empty(format!("{id} is not {what}"), missing)?)
}

fn write_down(lab: &Lab, one: &Registered, life: &mut Life, step: Step, who: &Who, json: bool) -> Result<bool> {
    let id = &one.experiment.id;
    let by = who.by.as_deref().unwrap_or(&one.experiment.owner);
    let entry = life.add(lab, id, &one.fixed, step, by, &who.note)?;
    if json {
        line(entry)?;
    } else {
        let runs = entry.step.evidence().map(|found| format!(", with {} runs", found.runs.len())).unwrap_or_default();
        print(&format!("{id} is {}{runs}.\n{}", entry.step.word(), into_git(id.as_str())))?;
    }
    Ok(true)
}

fn told(found: &Comparison, json: bool) -> Result<()> {
    if json { Ok(()) } else { print(&summary(found)) }
}

fn summary(comparison: &Comparison) -> String {
    let mut text = String::new();
    for found in &comparison.found {
        let half = match found.split {
            None => String::new(),
            Some(lab_core::task::Split::Development) => ", over the tasks to develop with".to_owned(),
            Some(lab_core::task::Split::Reserved) => ", over the reserved tasks".to_owned(),
        };
        let dataset = comparison.evidence.dataset;
        text += &format!("`{}`{half}, with {dataset} numbers: {}\n", comparison.arm, found.answer);
        for reason in &found.reasons {
            let holds = match reason.holds {
                lab_stats::decide::Holds::Yes => "yes",
                lab_stats::decide::Holds::No => "NO",
                lab_stats::decide::Holds::Unsure => "not sure",
            };
            text += &format!("  {holds:<8} {}\n", reason.why);
        }
        for note in &found.notes {
            text += &format!("  note     {note}\n");
        }
    }
    for note in &comparison.evidence.notes {
        text += &format!("  note     {note}\n");
    }
    text
}

fn propose(lab: &Lab, id: &str, who: &Who, json: bool) -> Result<bool> {
    let (one, mut life) = open(lab, id)?;
    register::must_be_good(&one, &register::tasks(lab).0, &format!("{id} is not proposed"))?;
    let step = Step::Proposed { parts: one.fixed.clone() };
    write_down(lab, &one, &mut life, step, who, json)
}

fn may_approve(lab: &Lab, by: &str, what: &str) -> Result<()> {
    let approvers = &lab.config.approvers;
    if approvers.iter().any(|one| same_person(one, by)) {
        return Ok(());
    }
    let why = if approvers.is_empty() {
        "nobody may: write who in `approvers` of lab.toml".to_owned()
    } else {
        format!("{by} is not in `approvers` of lab.toml")
    };
    Err(Refused::because(what, why).into())
}

/// Says something to whoever is at the terminal, with whatever a terminal would obey written out.
fn tell(text: &str) {
    eprintln!("{}", crate::redact::visible(text));
}

fn approve(lab: &Lab, id: &str, target: Option<PathBuf>, by: &str, note: &str, json: bool) -> Result<bool> {
    let (one, mut life) = open(lab, id)?;
    let refused = format!("{id} is not approved");
    may_approve(lab, by, &refused)?;
    let set = change::find(lab, &one.experiment.id)?;
    let measured = life.last_of(|step| matches!(step, Step::Measured(_))).and_then(|entry| match &entry.step {
        Step::Measured(found) => Some(found.clone()),
        _ => None,
    });
    let step = |touches: BTreeSet<Touches>, unchecked: bool, apart: BTreeSet<ExperimentId>| Step::Approved {
        arm: measured.as_ref().map(|found| found.arm.clone()).unwrap_or_default(),
        change: set.as_ref().map(|set| set.sha256.clone()).unwrap_or_default(),
        touches,
        unchecked,
        apart,
    };
    let nothing = step(BTreeSet::new(), false, BTreeSet::new());
    let mut missing = life.missing_for(&nothing, by, &one.experiment.id, &one.fixed);
    if set.is_none() {
        missing.push(format!("it has no change set, so nobody knows what they approve: `cc-lab change {id}`"));
    }
    Refused::unless_empty(refused, missing)?;
    let set = set.as_ref().context("there is a change set")?;

    tell(&format!("{id}: {}\n{}\n", one.experiment.title, one.experiment.hypothesis.trim()));
    tell(&measured.as_ref().map(summary).unwrap_or_default());
    let again = life.last_of(|step| matches!(step, Step::Reproduced(_)));
    if let Some((by, Step::Reproduced(found))) = again.map(|entry| (&entry.by, &entry.step)) {
        tell(&format!("Reproduced by {by}:\n{}", summary(found)));
    }
    for risk in &one.experiment.risks {
        tell(&format!("Risk: {risk}"));
    }
    let target =
        target.map(|path| std::fs::canonicalize(&path).with_context(|| path.display().to_string())).transpose()?;
    let swaps = match &target {
        Some(target) => {
            let folder = Folder::open(target).with_context(|| target.display().to_string())?;
            let swaps = set.against(&folder)?;
            tell(&format!("\nThis would change in {}:\n{}", target.display(), change::show(&swaps)));
            swaps
        }
        None => {
            tell("\nThis is what would be there (with --target FOLDER you see the changes):");
            let swaps = set.alone()?;
            for swap in &swaps {
                let what = if swap.becomes.is_some() { "" } else { " goes" };
                tell(&format!("{}{what}", swap.path.display()));
                if swap.becomes.is_some() {
                    tell(&change::show(std::slice::from_ref(swap)));
                }
            }
            swaps
        }
    };
    let touched = touches::of(&swaps, target.as_deref(), &Homes::here());
    for (what, why) in &touched {
        tell(&format!("\nThis touches {}, and that wants a yes of its own:\n  {}", what.words(), why.join("\n  ")));
        person::asks_for(&format!("{} of {id}", what.word()))?;
    }
    let unchecked = unseen::unchecked(&life);
    if let Some(why) = unchecked {
        tell(&format!("\n{why}. That wants a yes of its own."));
        person::asks_for(&format!("unchecked of {id}"))?;
    }
    let apart = unseen::apart(lab, &one, &life)?;
    if !apart.is_empty() {
        let each: String = apart.iter().map(|(id, why)| format!("\n  {id}: {why}")).collect();
        tell(&format!(
            "\nThis is in place already, and nobody has shown that this change was measured together with it. What two \
             changes win does not add up, and that wants a yes of its own:{each}"
        ));
        person::asks_for(&format!("combination of {id}"))?;
    }
    person::asks_for(&format!("approve {id}"))?;
    let step = step(touched.into_keys().collect(), unchecked.is_some(), apart.into_keys().collect());
    write_down(lab, &one, &mut life, step, &Who { by: Some(by.to_owned()), note: note.to_owned() }, json)
}

fn reject(lab: &Lab, id: &str, by: &str, why: &str, json: bool) -> Result<bool> {
    let (one, mut life) = open(lab, id)?;
    let refused = format!("{id} is not rejected");
    may_approve(lab, by, &refused)?;
    anyhow::ensure!(!why.trim().is_empty(), "say why: --why");
    let step = Step::Rejected { why: why.trim().to_owned() };
    Refused::unless_empty(refused, life.missing_for(&step, by, &one.experiment.id, &one.fixed))?;
    tell(&format!("{id}: {}\nThis is for good.", one.experiment.title));
    person::asks_for(&format!("reject {id}"))?;
    write_down(lab, &one, &mut life, step, &Who { by: Some(by.to_owned()), note: String::new() }, json)
}

fn make(folder: &std::path::Path, from: Option<&std::path::Path>, refer: bool, json: bool) -> Result<bool> {
    let near = [std::env::current_exe(), std::env::current_dir()].into_iter().flatten().collect::<Vec<_>>();
    let repository = match from {
        Some(from) if !from.is_dir() => bail!("{} is not a folder", from.display()),
        Some(from) => Some(from.to_owned()),
        None => init::repository(&near),
    };
    let mut did = init::init(folder, repository.as_deref(), refer)?;
    // Whoever has the programs of a release has no repository, and the prices next to them.
    let program = std::env::current_exe().and_then(|program| program.canonicalize());
    if repository.is_none()
        && let Some(next) = program.as_deref().ok().and_then(std::path::Path::parent)
    {
        init::prices(&mut did, &next.join(init::PRICES))?;
    }
    if json {
        line(&did)?;
        return Ok(true);
    }
    let mut text = format!("The lab is in {}\n", did.lab.display());
    for (word, all) in [("made", &did.made), ("kept", &did.kept), ("note", &did.notes)] {
        for one in all {
            text += &format!("  {word}  {one}\n");
        }
    }
    print(&(text + "What is missing for each line of research: cc-lab doctor"))?;
    Ok(true)
}

fn look(lab: &Lab, json: bool) -> Result<bool> {
    let all = doctor::doctor(lab);
    let mut text = String::new();
    for one in &all {
        if json {
            line(one)?;
        }
        let how = match one.how {
            doctor::How::Good => "ok",
            doctor::How::Without => "-",
            doctor::How::Missing => "MISSING",
        };
        text += &format!("{how:<8} {:<14} {}\n", one.about, one.what);
    }
    if !json {
        print(&text)?;
    }
    Ok(!all.iter().any(|one| one.how == doctor::How::Missing))
}

/// A line of a list.
#[derive(Serialize)]
struct Row<'a> {
    id: &'a ExperimentId,
    state: Stand,
    impact: Option<Level>,
    line: Option<Line>,
    title: &'a str,
    /// The last answer with its improvement, if there is one.
    answer: Option<lab_stats::Answer>,
    improvement: Option<f64>,
    trouble: bool,
}

fn experiments(lab: &Lab, what: Experiments, json: bool) -> Result<bool> {
    match what {
        Experiments::List(filter) => list(lab, &filter, false, json),
        Experiments::Backlog(filter) => list(lab, &filter, true, json),
        Experiments::New(new) => {
            let (id, path) = register::write_new(lab, &new)?;
            if json {
                line(&json!({ "id": id, "file": path }))?;
            } else {
                print(&format!("{}\nFill it in, and then: cc-lab experiments check {id}", path.display()))?;
            }
            Ok(true)
        }
        Experiments::Show { id } => show(lab, &id, json),
        Experiments::Check { ids } => check(lab, &ids, json),
    }
}

fn list(lab: &Lab, filter: &Filter, backlog: bool, json: bool) -> Result<bool> {
    let known = Known::read(lab)?;
    let mut rows: Vec<_> = known.lives.iter().filter_map(|(id, life)| row(&known, id, life, filter)).collect();
    if backlog {
        rows.retain(|row| {
            row.impact.is_some() && !matches!(row.state, Stand::Adopted | Stand::Rejected | Stand::RolledBack)
        });
        // What could give the most goes first and, of those, what is nearest to an answer. Never what is easiest.
        rows.sort_by_key(|row| std::cmp::Reverse((row.impact, row.state)));
    }
    let mut text = String::new();
    for row in &rows {
        if json {
            line(row)?;
            continue;
        }
        let say = |value: Option<String>| value.unwrap_or_else(|| "?".into());
        let impact = say(row.impact.and_then(|one| Some(serde_json::to_value(one).ok()?.as_str()?.to_owned())));
        let of = say(row.line.map(status::word));
        let answer = row.answer.map(|answer| match row.improvement {
            Some(improvement) => format!(" ({answer}, {:+.1}%)", improvement * 100.0),
            None => format!(" ({answer})"),
        });
        let trouble = if row.trouble { "  LOOK: cc-lab experiments check" } else { "" };
        let answer = answer.unwrap_or_default();
        text += &format!("{:<9} {:<11} {impact:<7} {of:<14} {}{answer}{trouble}\n", row.id, row.state, row.title);
    }
    if !json {
        for (path, why) in &known.register.problems {
            eprintln!("{}: {}", path.display(), why.lines().next().unwrap_or_default());
        }
        if rows.is_empty() {
            eprintln!("there is none");
        }
        if !text.is_empty() {
            print(&text)?;
        }
    }
    Ok(true)
}

fn row<'a>(known: &'a Known, id: &'a ExperimentId, life: &'a Life, filter: &Filter) -> Option<Row<'a>> {
    let one = known.register.all.get(id);
    let experiment = one.map(|one| &one.experiment);
    let state = life.stand();
    let found = life.entries.iter().rev().find_map(|entry| match &entry.step {
        Step::Measured(found) | Step::Reproduced(found) => found.main(),
        _ => None,
    });
    let row = Row {
        id,
        state,
        impact: experiment.map(|one| one.impact),
        line: experiment.map(|one| one.line),
        title: experiment.map_or("(its file is not there any more)", |one| &one.title),
        answer: found.map(|found| found.answer),
        improvement: found.and_then(|found| Some(found.improvement.as_ref()?.estimate)),
        trouble: !life.problems.is_empty() || one.is_none_or(|one| !life.edited(&one.fixed).is_empty()),
    };
    if filter.line.is_some_and(|line| row.line != Some(line)) {
        return None;
    }
    if filter.state.as_ref().is_some_and(|wanted| state.to_string() != wanted.trim().to_lowercase().replace('_', " ")) {
        return None;
    }
    if let Some(text) = &filter.find {
        let text = text.to_lowercase();
        let words = experiment.into_iter().flat_map(|one| {
            [&one.title, &one.hypothesis, &one.owner, &one.rollback].into_iter().chain(&one.risks).map(String::as_str)
        });
        let mut all = words.chain(crate::ledger::words(life)).chain([id.as_str()]);
        if !all.any(|one| one.to_lowercase().contains(&text)) {
            return None;
        }
    }
    Some(row)
}

fn incidents(lab: &Lab, what: Incidents, json: bool) -> Result<bool> {
    let (all, before) = match what {
        Incidents::Add { from, to, about, what } => {
            let one = Incident { from, to, about, what: what.trim().to_owned() };
            incident::add(lab, &one)?;
            (vec![one], format!("written in {}\n", lab.incidents().display()))
        }
        Incidents::List => (incident::read(lab)?, String::new()),
    };
    if json {
        all.iter().try_for_each(line)?;
        return Ok(true);
    }
    let lines: String = all.iter().map(|one| format!("{one}\n")).collect();
    print(if all.is_empty() { "nobody has written down any incident" } else { &lines })?;
    if !before.is_empty() {
        eprint!("{before}");
    }
    Ok(true)
}

fn show(lab: &Lab, id: &str, json: bool) -> Result<bool> {
    let (one, life) = open(lab, id)?;
    let found = register::check(&one, &register::tasks(lab).0);
    let edited = life.edited(&one.fixed);
    if json {
        line(&json!({
            "experiment": one.experiment, "file": one.path, "state": life.stand(), "entries": life.entries,
            "edited": edited, "broken": life.problems, "check": found,
        }))?;
        return Ok(true);
    }
    let mut text = format!("{id}: {}\n{}\n\n", one.experiment.title, one.path.display());
    text += &format!("{}\n\n", one.experiment.hypothesis.trim());
    text += &format!("{}\n", life.stand());
    for entry in &life.entries {
        let more = match &entry.step {
            Step::Rejected { why } | Step::RolledBack { why, .. } => format!(": {why}"),
            Step::Measured(found) | Step::Reproduced(found) => {
                found.main().map(|main| format!(": {}", main.answer)).unwrap_or_default()
            }
            _ => String::new(),
        };
        let note = if entry.note.is_empty() { String::new() } else { format!(" ({})", entry.note) };
        text +=
            &format!("  {}  {} by {}{more}{note}\n", entry.at.strftime("%Y-%m-%d %H:%M"), entry.step.word(), entry.by);
    }
    text += &troubles(&found, &life, &edited);
    print(&text)?;
    Ok(true)
}

fn troubles(found: &Checked, life: &Life, edited: &[String]) -> String {
    let broken = life.problems.iter().map(|one| ("BROKEN", one.clone()));
    let edited = edited.iter().map(|one| ("EDITED", format!("`{one}` changed after it was proposed")));
    let problems = found.problems.iter().map(|one| ("PROBLEM", one.clone()));
    let notes = found.notes.iter().map(|one| ("note", one.clone()));
    let all = broken.chain(edited).chain(problems).chain(notes);
    all.map(|(word, text)| format!("  {word:<8} {text}\n")).collect()
}

fn check(lab: &Lab, ids: &[String], json: bool) -> Result<bool> {
    let known = Known::read(lab)?;
    let (tasks, broken) = register::tasks(lab);
    let mut good = true;
    let mut text = String::new();
    if ids.is_empty() {
        for (path, why) in known.register.problems.iter().chain(&broken) {
            good = false;
            if json {
                line(&json!({ "file": path, "problems": [why] }))?;
            }
            text += &format!("{}\n  PROBLEM  {why}\n", path.display());
        }
    }
    for id in ids {
        known.register.get(id)?;
    }
    for (id, life) in &known.lives {
        if !ids.is_empty() && !ids.iter().any(|one| one == id.as_str()) {
            continue;
        }
        let (found, edited) = match known.register.all.get(id) {
            Some(one) => (register::check(one, &tasks), life.edited(&one.fixed)),
            None => {
                let gone = "something was decided about it, and its file is not there any more".to_owned();
                (Checked { problems: vec![gone], notes: Vec::new() }, Vec::new())
            }
        };
        let fine = found.problems.is_empty() && life.problems.is_empty() && edited.is_empty();
        good &= fine;
        if json {
            line(&json!({
                "id": id, "good": fine, "problems": found.problems, "notes": found.notes, "edited": edited,
                "broken": life.problems,
            }))?;
        }
        text += &format!("{id}  {}\n{}", if fine { "ok" } else { "NOT GOOD" }, troubles(&found, life, &edited));
    }
    if !json {
        print(&text)?;
    }
    Ok(good)
}

fn phases(lab: &Lab, json: bool) -> Result<bool> {
    let known = Known::read(lab)?;
    let baselines =
        known.lives.values().any(|life| life.last_of(|step| matches!(step, Step::Baseline { .. })).is_some());
    // Without a baseline there is nothing to compare today with.
    let aged = if baselines {
        stale::today(lab, &known.lives)
            .map(|today| stale::stale(&known.register, &known.lives, &today, false))
            .map_err(|problem| format!("{problem:#}"))
    } else {
        Ok(Vec::new())
    };
    let all = status::status(lab, &known, aged)?;
    let mut text = String::new();
    for phase in &all {
        if json {
            line(phase)?;
        }
        let done = phase.needs.iter().filter(|need| need.is == Is::Done).count();
        let how = if phase.finished { "finished".to_owned() } else { format!("{done} of {}", phase.needs.len()) };
        text += &format!("Phase {}  {}  ({how})\n", phase.number, phase.name);
        for need in &phase.needs {
            let is = match need.is {
                Is::Done => "done",
                Is::Missing => "missing",
                Is::Unknown => "unknown",
            };
            text += &format!("  {is:<8} {}: {}\n", need.what, need.why);
        }
    }
    if !json {
        print(&text)?;
    }
    Ok(true)
}

fn old(lab: &Lab, all: bool, environment: Option<PathBuf>, json: bool) -> Result<bool> {
    let known = Known::read(lab)?;
    let today = match environment {
        Some(path) => {
            let text = std::fs::read_to_string(&path).with_context(|| path.display().to_string())?;
            serde_json::from_str(&text).with_context(|| path.display().to_string())?
        }
        None => stale::today(lab, &known.lives)?,
    };
    let found = stale::stale(&known.register, &known.lives, &today, all);
    let mut text = String::new();
    for one in &found {
        if json {
            line(one)?;
        }
        let age = match one.age {
            stale::Age::Good => "good",
            stale::Age::Stale => "REPEAT",
            stale::Age::Unknown => "unknown",
        };
        let day = one.measured.strftime("%Y-%m-%d");
        text += &format!("{age:<8} {:<9} {:<11} measured on {day}\n", one.experiment, one.stand);
        for why in &one.why {
            text += &format!("           {why}\n");
        }
    }
    if !json {
        print(if found.is_empty() { "there is no baseline yet" } else { &text })?;
    }
    Ok(!found.iter().any(|one| one.age == stale::Age::Stale))
}
