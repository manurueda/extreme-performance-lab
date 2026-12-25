//! Prepares experiments with prompts and instructions, and judges what comes out of them. It never calls a model.

use anyhow::{Context, Result, ensure};
use cc_prompt::units::Document;
use cc_prompt::{TOKENS_METHOD, ablate, collect, done, files, lint, prefix, recall, review, split, version};
use clap::{Args, Parser, Subcommand};
use lab_core::lab::Lab;
use lab_core::task::{Split, Task};
use lab_stats::Interval;
use serde::Serialize;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "cc-prompt", version, about)]
struct Cli {
    /// Answer in JSON, one object on each line.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    what: What,
}

#[derive(Subcommand)]
enum What {
    /// The parts of a file of instructions, and a variant without each of them with the experiment that compares them.
    Ablate(Ablate),
    /// Up to where requests, or texts, begin the same as the one before, and what breaks that.
    Prefix {
        /// Bodies of requests in JSON, `.jsonl` with one on each line, or plain texts. In the order in which they went.
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// What is said twice, what contradicts itself, and what points to nothing.
    Lint {
        /// Files of instructions. What is said in two of them is found too.
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// Which tasks are to develop with, and which are kept apart.
    Split {
        /// Tasks, or folders with tasks in them.
        #[arg(required = true)]
        folders: Vec<PathBuf>,
        /// Which part of them is kept apart.
        #[arg(long, default_value_t = 1.0 / 3.0, hide_default_value = true, value_name = "PART")]
        reserved: f64,
        /// What it is drawn from.
        #[arg(long, default_value_t = 1)]
        seed: u64,
        /// Write it in each `task.toml`. Without this it is only said.
        #[arg(long)]
        write: bool,
    },
    /// Two results side by side, without saying whose they are.
    #[command(subcommand)]
    Review(Review),
    /// Numbered facts in a prompt, to see what a resume or a summary loses.
    #[command(subcommand)]
    Recall(Recall),
    /// Versions of prompts and configuration, and how to go back.
    #[command(subcommand)]
    Version(Version),
}

#[derive(Args)]
struct Ablate {
    /// `CLAUDE.md`, or any other file of instructions.
    file: PathBuf,
    /// Which parts to try.
    #[arg(long, value_enum, default_value_t)]
    by: ablate::By,
    /// What to do to each part.
    #[arg(long = "do", value_enum, default_value_t)]
    change: ablate::Change,
    /// With `--do to-rule`, the files that the rule is for, such as `src/**`. It can be said several times.
    #[arg(long, value_name = "PATTERN")]
    paths: Vec<String>,
    /// Only these parts, by the names that this command says without `--out`. Also those that look critical.
    #[arg(long, value_delimiter = ',', value_name = "PARTS")]
    only: Vec<String>,
    /// Write the experiment here, and the variants in `variants/` inside: the `experiments` of your lab.
    #[arg(long, value_name = "FOLDER", requires_all = ["id", "owner", "task", "model", "effort"])]
    out: Option<PathBuf>,
    /// The name of the experiment, such as `EXP-0100`.
    #[arg(long)]
    id: Option<String>,
    /// Who answers for the experiment.
    #[arg(long)]
    owner: Option<String>,
    /// Which tasks to run it with.
    #[arg(long, value_delimiter = ',')]
    task: Vec<String>,
    /// The model, by its whole name.
    #[arg(long)]
    model: Option<String>,
    /// The effort.
    #[arg(long)]
    effort: Option<String>,
    /// What Claude Code may do without asking: nobody is there to answer. Each run has a copy of its task, and that is no
    /// sandbox.
    #[arg(long, default_value = "bypassPermissions", value_name = "MODE")]
    permission_mode: String,
    /// How many blocks.
    #[arg(long, default_value_t = 10)]
    blocks: u32,
    /// What the order of the runs is drawn from.
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// A check that no variant may fail if the whole file passes it.
    #[arg(long = "critical-check", value_name = "CHECK")]
    critical_checks: Vec<String>,
    /// What the file is called in the copy of the task.
    #[arg(long, default_value = "CLAUDE.md", value_name = "PATH")]
    target: String,
    /// Add the text to the instructions of the system, in place of putting a file in the copy.
    #[arg(long, conflicts_with = "target")]
    as_system_prompt: bool,
    /// More variants than this are a mistake: each of them runs with every task in every block.
    #[arg(long, default_value_t = 24)]
    most: usize,
}

#[derive(Subcommand)]
enum Review {
    /// Writes the packets, the sheet to fill, and the key that nobody else sees.
    Make {
        /// The results of the baseline: a file or a folder for each one, with the same names as in the other.
        #[arg(long, value_name = "NAME=FOLDER")]
        baseline: String,
        /// The results of the candidate.
        #[arg(long, value_name = "NAME=FOLDER")]
        candidate: String,
        /// Where the packets go. This is what the reviewer gets.
        #[arg(long, value_name = "FOLDER")]
        out: PathBuf,
        /// Where the key goes. The reviewer does not get it.
        #[arg(long, value_name = "FILE")]
        key: PathBuf,
        /// What the order is drawn from. Whoever knows it can work out the order.
        #[arg(long)]
        seed: u64,
    },
    /// Copies what two arms of an experiment made into two folders, as `make` wants them.
    Collect {
        /// Such as EXP-0002.
        experiment: String,
        /// The arm that is the baseline.
        #[arg(long, value_name = "ARM")]
        baseline: String,
        /// The arm that somebody proposes.
        #[arg(long, value_name = "ARM")]
        candidate: String,
        /// Where they go: a folder that is new or empty.
        #[arg(long, value_name = "FOLDER")]
        out: PathBuf,
        /// The folder of the lab. Without it, the nearest one above with a `lab.toml`.
        #[arg(long, env = lab_core::lab::VARIABLE, value_name = "FOLDER")]
        lab: Option<PathBuf>,
    },
    /// Says whose each one was, once the sheets are full.
    Open {
        /// The key that `make` wrote.
        #[arg(long, value_name = "FILE")]
        key: PathBuf,
        /// The sheets, one for each reviewer.
        #[arg(required = true)]
        sheets: Vec<PathBuf>,
        /// How sure the intervals are.
        #[arg(long, default_value_t = 0.95)]
        confidence: f64,
        /// The lab where the runs are, if the work came from `collect`: the answer is kept there. Without it, the
        /// nearest one above with a `lab.toml`.
        #[arg(long, env = lab_core::lab::VARIABLE, value_name = "FOLDER")]
        lab: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum Recall {
    /// Plants facts in a text. The answer is the question to ask afterwards.
    Plant {
        /// The text that goes in first.
        file: PathBuf,
        /// How many facts.
        #[arg(long, default_value_t = 20)]
        facts: usize,
        /// What the facts are drawn from. Another one for each run, so that no memory of an earlier one helps.
        #[arg(long)]
        seed: u64,
        /// Where the text with the facts goes.
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
        /// Where what was planted goes. Out of reach of Claude Code.
        #[arg(long, value_name = "FILE")]
        key: PathBuf,
    },
    /// Says in a later text that some of the facts have changed. The answer is the question to ask afterwards.
    Change {
        /// The text that goes in later.
        file: PathBuf,
        /// How many facts change. Which ones, and to what, depends only on the key.
        #[arg(long, default_value_t = 8)]
        facts: usize,
        /// What `plant` wrote.
        #[arg(long, value_name = "FILE")]
        key: PathBuf,
        /// Where the text with the changes goes.
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
        /// Where the key goes that has how everything is now, and how it was. This is the one for `score`.
        #[arg(long, value_name = "FILE")]
        new_key: PathBuf,
    },
    /// Counts what an answer remembers.
    Score {
        /// What `plant` wrote.
        #[arg(long, value_name = "FILE")]
        key: PathBuf,
        /// The answers: before the resume, after it.
        #[arg(required = true)]
        answers: Vec<PathBuf>,
    },
}

#[derive(Subcommand)]
enum Version {
    /// Keeps a folder or a file as the next version.
    Keep {
        /// What to keep.
        from: PathBuf,
        #[command(flatten)]
        store: Store,
        /// What it is about.
        #[arg(long, default_value = "")]
        note: String,
        /// Keep it even if something looks like a secret.
        #[arg(long)]
        with_secrets: bool,
    },
    /// The versions that there are.
    List {
        #[command(flatten)]
        store: Store,
    },
    /// The changes from one version to another, as `git apply` takes them.
    Diff {
        /// The first one.
        from: String,
        /// The other one.
        to: String,
        #[command(flatten)]
        store: Store,
    },
    /// Writes a version in a folder that is new or empty. It does not touch what is in use.
    Write {
        /// Which one.
        name: String,
        /// Where.
        #[arg(long, value_name = "FOLDER")]
        to: PathBuf,
        #[command(flatten)]
        store: Store,
    },
    /// The patch that would bring a folder that is in use to a version. It applies nothing.
    Against {
        /// Which one.
        name: String,
        /// The folder that is in use.
        folder: PathBuf,
        #[command(flatten)]
        store: Store,
    },
}

#[derive(Args)]
struct Store {
    /// The folder with the versions.
    #[arg(long = "in", value_name = "FOLDER")]
    store: PathBuf,
}

/// What a command answers: for people, for programs, and whether it is a yes.
struct Answer {
    text: String,
    json: Vec<serde_json::Value>,
    yes: bool,
}

impl Answer {
    fn new(text: impl Into<String>, json: &impl Serialize) -> Result<Self> {
        Ok(Self { text: text.into(), json: vec![serde_json::to_value(json)?], yes: true })
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let answer = match cli.what {
        What::Ablate(asked) => ablate(&asked),
        What::Prefix { files } => prefix(&files),
        What::Lint { files } => lint(&files),
        What::Split { folders, reserved, seed, write } => split(&folders, reserved, seed, write),
        What::Review(asked) => review(asked),
        What::Recall(asked) => recall(asked),
        What::Version(asked) => version(asked),
    };
    match answer.and_then(|answer| print(&answer, cli.json).map(|()| answer.yes)) {
        Ok(yes) => ExitCode::from(u8::from(!yes)),
        Err(problem) => {
            eprintln!("cc-prompt: {problem:#}");
            ExitCode::from(2)
        }
    }
}

fn print(answer: &Answer, json: bool) -> Result<()> {
    let mut text = String::new();
    if json {
        for one in &answer.json {
            let _ = writeln!(text, "{one}");
        }
    } else {
        text.push_str(&answer.text);
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
    }
    let mut out = std::io::stdout().lock();
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        // Whoever was reading has seen enough.
        Err(problem) if problem.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        other => other.context("standard output"),
    }
}

fn percent(interval: &Interval) -> String {
    let all = [interval.estimate, interval.low, interval.high].map(|share| share * 100.0);
    format!("{:.0}% (from {:.0}% to {:.0}%)", all[0], all[1], all[2])
}

fn ablate(asked: &Ablate) -> Result<Answer> {
    let document = Document::new(files::read_text(&asked.file)?);
    let (variants, kept) = ablate::variants(&document, asked.by, asked.change, &asked.only, &asked.paths)?;
    let mut text = String::new();
    for one in &variants {
        let _ = writeln!(text, "{:<14} ~{:>5} tokens  {}", one.name, one.tokens, one.excerpt);
    }
    for one in &kept {
        let _ = writeln!(text, "{:<14} stays: {}  {}", one.id, one.why, one.excerpt);
    }
    let _ = writeln!(text, "Tokens are estimated {TOKENS_METHOD}.");
    let mut json = serde_json::json!({ "variants": variants, "kept": kept, "tokens_method": TOKENS_METHOD });
    if let Some(out) = &asked.out {
        ensure!(
            variants.len() <= asked.most,
            "{} variants are more than {}: choose with --only or --by section, or say --most",
            variants.len(),
            asked.most
        );
        let said = |value: &Option<String>, name: &str| value.clone().with_context(|| format!("--{name} is missing"));
        let plan = ablate::Plan {
            id: said(&asked.id, "id")?,
            owner: said(&asked.owner, "owner")?,
            tasks: asked.task.clone(),
            model: said(&asked.model, "model")?,
            effort: said(&asked.effort, "effort")?,
            permission_mode: asked.permission_mode.clone(),
            blocks: asked.blocks,
            seed: asked.seed,
            critical_checks: asked.critical_checks.clone(),
            target: (!asked.as_system_prompt).then(|| asked.target.clone()),
        };
        let path = ablate::write(out, &document, &variants, asked.change, &plan)?;
        let runs = (variants.len() + 1) * plan.tasks.len() * plan.blocks as usize;
        let _ = writeln!(text, "Written: {}. It is {runs} runs of Claude Code.", path.display());
        json["experiment"] = serde_json::to_value(&path)?;
        json["runs"] = runs.into();
    }
    Ok(Answer { text, json: vec![json], yes: true })
}

fn prefix(paths: &[PathBuf]) -> Result<Answer> {
    let mut requests = Vec::new();
    for path in paths {
        // A request can be larger than a file of instructions: it has the whole conversation.
        let bytes = files::read(path, 256 << 20)?;
        let text = String::from_utf8(bytes).with_context(|| format!("{} is not text", path.display()))?;
        requests.extend(prefix::Request::read(&path.display().to_string(), &text)?);
    }
    let pairs = prefix::compare(&requests)?;
    let mut text = String::new();
    for pair in &pairs {
        let _ = writeln!(text, "{} → {}", pair.before, pair.after);
        let where_to =
            pair.parts_at.as_ref().map_or("all of the first one".to_owned(), |place| format!("until {place}"));
        let _ = writeln!(
            text,
            "  the same: {where_to}, {} blocks, ~{} of ~{} tokens",
            pair.blocks, pair.stable_tokens, pair.all_tokens
        );
        if let Some(marked) = pair.marked_tokens {
            let _ = writeln!(text, "  with the marks that they have, the cache can give ~{marked} tokens");
        }
        if pair.lost_tokens > 0 {
            let _ =
                writeln!(text, "  lost: ~{} tokens that come later are the same, and are read again", pair.lost_tokens);
        }
        for cause in &pair.causes {
            let why = serde_json::to_value(cause.why)?.as_str().unwrap_or_default().replace('_', " ");
            let _ = writeln!(text, "  {}: {why}: {}", cause.place, cause.what);
        }
    }
    let _ = writeln!(
        text,
        "Tokens are estimated {TOKENS_METHOD}. What the cache really gave is in the usage of each answer."
    );
    let json = pairs.iter().map(serde_json::to_value).collect::<Result<_, _>>()?;
    Ok(Answer { text, json, yes: pairs.iter().all(|pair| pair.stable) })
}

fn lint(paths: &[PathBuf]) -> Result<Answer> {
    let (path, home) = (std::env::var_os("PATH"), std::env::var_os("HOME").map(PathBuf::from));
    let report = lint::lint(paths, path.as_deref(), home.as_deref())?;
    let mut text = String::new();
    for one in &report.findings {
        let what = serde_json::to_value(one.what)?.as_str().unwrap_or_default().replace('_', " ");
        let _ = write!(text, "{}:{}: {what}: {}", one.file.display(), one.line, one.say);
        if let Some((file, line)) = &one.other {
            let _ = write!(text, " ({}:{line})", file.display());
        }
        text.push('\n');
    }
    for one in &report.sizes {
        let _ = writeln!(
            text,
            "{}: {} bytes, {} lines, ~{} tokens, estimated {TOKENS_METHOD}",
            one.file.display(),
            one.bytes,
            one.lines,
            one.estimated_tokens
        );
    }
    for note in &report.notes {
        let _ = writeln!(text, "note: {note}");
    }
    let yes = report.findings.is_empty();
    Ok(Answer { yes, ..Answer::new(text, &report)? })
}

fn split(folders: &[PathBuf], reserved: f64, seed: u64, write: bool) -> Result<Answer> {
    let mut places = Vec::new();
    for folder in folders {
        if folder.join("task.toml").is_file() {
            places.push(folder.clone());
            continue;
        }
        let entries = std::fs::read_dir(folder).with_context(|| folder.display().to_string())?;
        for entry in entries {
            let inside = entry?.path();
            if inside.join("task.toml").is_file() {
                places.push(inside);
            }
        }
    }
    places.sort();
    let tasks: Vec<Task> = places.iter().map(|folder| Task::read(folder)).collect::<Result<_, _>>()?;
    let assigned = split::assign(&tasks, reserved, seed)?;
    if write {
        // First all of them, so that one that cannot be written does not leave half of them.
        let mut new = Vec::new();
        for one in assigned.iter().filter(|one| one.before != one.after) {
            let task = tasks.iter().find(|task| task.id.as_str() == one.id).context("a task went missing")?;
            let path = task.folder.join("task.toml");
            new.push((
                split::rewrite(&files::read_text(&path)?, one.after).with_context(|| path.display().to_string())?,
                path,
            ));
        }
        for (text, path) in new {
            lab_core::jsonl::replace(&path, text.as_bytes())?;
        }
    }
    let word = |split| if split == Split::Reserved { "reserved" } else { "development" };
    let mut text = String::new();
    let mut seen = Vec::new();
    for one in &assigned {
        let size = format!("{:?}", one.size).to_lowercase();
        let before = if one.before == one.after { String::new() } else { format!("  (it was {})", word(one.before)) };
        let _ = writeln!(text, "{:<12} {size:<7} {}{before}", one.id, word(one.after));
        if one.before == Split::Development && one.after == Split::Reserved {
            seen.push(one.id.as_str());
        }
    }
    if !seen.is_empty() {
        let _ = writeln!(
            text,
            "If somebody has already optimised with these, they are not good to keep apart: {}",
            seen.join(", ")
        );
    }
    if !write && assigned.iter().any(|one| one.before != one.after) {
        text.push_str("Nothing was written: for that, --write.\n");
    }
    let json = assigned.iter().map(serde_json::to_value).collect::<Result<_, _>>()?;
    Ok(Answer { text, json, yes: true })
}

/// `NAME=FOLDER`, in its two halves.
fn side(said: &str) -> Result<review::Side<'_>> {
    let (name, folder) = said.split_once('=').with_context(|| format!("`{said}` is not NAME=FOLDER"))?;
    Ok(review::Side { name, folder: Path::new(folder) })
}

fn review(asked: Review) -> Result<Answer> {
    match asked {
        Review::Collect { experiment, baseline, candidate, out, lab } => {
            let lab = Lab::find(lab.as_deref())?;
            let made = collect::collect(&lab, &experiment.as_str().into(), [&baseline, &candidate], &out)?;
            let mut text = format!("{} results of each arm are in {}.\n", made.pairs.len(), out.display());
            for (name, why) in &made.left_out {
                let _ = writeln!(text, "left out: {name}, {why}");
            }
            let _ = writeln!(
                text,
                "Next: cc-prompt review make --baseline '{baseline}={}' --candidate '{candidate}={}' --out … --key … \
                 --seed …",
                made.baseline.display(),
                made.candidate.display()
            );
            Answer::new(text, &made)
        }
        Review::Make { baseline, candidate, out, key, seed } => {
            let made = review::prepare(side(&baseline)?, side(&candidate)?, &out, &key, seed)?;
            let mut text = format!(
                "{} packets and the sheet are in {}. The key is in {}: keep it to yourself.\n",
                made.packets,
                out.display(),
                key.display()
            );
            if made.identical > 0 {
                let _ = writeln!(
                    text,
                    "{} results were identical: they have no packet, and count as a draw.",
                    made.identical
                );
            }
            for warning in &made.warnings {
                let _ = writeln!(text, "careful: {warning}");
            }
            Answer::new(text, &made)
        }
        Review::Open { key, sheets, confidence, lab } => {
            let key: review::Key = lab_core::read_toml(&key)?;
            let sheets: Vec<review::Sheet> =
                sheets.iter().map(|path| lab_core::read_toml(path)).collect::<Result<_, _>>()?;
            let opened = review::open(&key, &sheets, confidence)?;
            // Before anybody hears whose each one was: what is said and not kept would have to be done again, and blind it
            // could not be any more.
            let kept = match &key.of {
                Some(_) => done::keep(&Lab::find(lab.as_deref())?, &key, &sheets, &opened)?,
                None => None,
            };
            let [baseline, candidate] = &opened.arms;
            let mut text = format!(
                "{candidate} was better {} times, {baseline} {} times, and neither {} times.\n",
                opened.candidate_better, opened.baseline_better, opened.draws
            );
            match &opened.preferred {
                Some(preferred) => {
                    let say = if preferred.low > 0.5 {
                        format!("{candidate} is preferred")
                    } else if preferred.high < 0.5 {
                        format!("{baseline} is preferred")
                    } else {
                        "this does not say which one is better".to_owned()
                    };
                    let _ = writeln!(text, "When one was better, it was {candidate} {}: {say}.", percent(preferred));
                }
                None => text.push_str("There was never a better one.\n"),
            }
            for one in &opened.criteria {
                let higher = one
                    .difference
                    .as_ref()
                    .map(|by| format!(": {candidate} is {:+.2} (from {:+.2} to {:+.2})", by.estimate, by.low, by.high));
                let (word, old, new) = (one.word(), one.baseline, one.candidate);
                let higher = higher.unwrap_or_default();
                let _ = writeln!(text, "{word}, from 1 to 5: {baseline} {old:.2}, {candidate} {new:.2}{higher}.");
            }
            if let Some(by) = &opened.score_difference {
                let _ = writeln!(
                    text,
                    "As a whole, from 1 to 5: {candidate} is {:+.2} (from {:+.2} to {:+.2}).",
                    by.estimate, by.low, by.high
                );
            }
            if let Some(first) = opened.first_preferred.as_ref().filter(|first| !first.contains(0.5)) {
                let _ = writeln!(
                    text,
                    "careful: the first one of the packet was preferred {}. Did they look at the work?",
                    percent(first)
                );
            }
            if let Some((agreed, all)) = opened.agreed {
                let _ = writeln!(text, "The reviewers agreed on {agreed} of {all} packets.");
            }
            if let (Some(path), Some(why)) = (&kept, &opened.does_not_count) {
                let _ =
                    writeln!(text, "It is kept in {}. It does not count for the experiment: {why}.", path.display());
            } else if let (Some(path), Some(of)) = (&kept, &key.of) {
                let _ = writeln!(
                    text,
                    "It is kept in {}, and `cc-report experiment {}` says it.",
                    path.display(),
                    of.experiment
                );
            }
            Answer::new(text, &opened)
        }
    }
}

/// Writes a text with facts and its key, and answers with the question.
fn planted_in(out: &Path, text: &str, key: &Path, made: &recall::Key) -> Result<Answer> {
    ensure!(
        !out.exists() && !key.exists(),
        "{} or {} is there already, and nothing is written over",
        out.display(),
        key.display()
    );
    files::write_new(key, toml::to_string(made)?.as_bytes())?;
    files::write_new(out, text.as_bytes())?;
    let question = made.question();
    let changed = made.facts.iter().filter(|fact| !fact.was.is_empty()).count();
    let json = serde_json::json!({ "facts": made.facts.len(), "changed": changed, "question": question });
    Answer::new(question, &json)
}

fn recall(asked: Recall) -> Result<Answer> {
    match asked {
        Recall::Plant { file, facts, seed, out, key } => {
            let (planted, made) = recall::plant(&files::read_text(&file)?, facts, seed)?;
            planted_in(&out, &planted, &key, &made)
        }
        Recall::Change { file, facts, key, out, new_key } => {
            let before: recall::Key = lab_core::read_toml(&key)?;
            let (changed, made) = recall::change(&files::read_text(&file)?, &before, facts)?;
            planted_in(&out, &changed, &new_key, &made)
        }
        Recall::Score { key, answers } => {
            let key: recall::Key = lab_core::read_toml(&key)?;
            let mut text = String::new();
            let mut json = Vec::new();
            let mut before: Option<recall::Score> = None;
            for path in &answers {
                let score = recall::score(&key, &files::read_text(path)?)?;
                let _ = writeln!(text, "{}: {} right, of {}", path.display(), percent(&score.right), key.facts.len());
                let list = |ones: &[usize]| ones.iter().map(usize::to_string).collect::<Vec<_>>().join(", ");
                let not_right =
                    [("as it was before", &score.old_ones), ("wrong", &score.wrong_ones), ("lost", &score.lost_ones)];
                for (what, ones) in not_right {
                    if !ones.is_empty() {
                        let _ = writeln!(text, "  {what}: {}", list(ones));
                    }
                }
                let thirds = score.thirds.map(|(right, all)| format!("{right} of {all}"));
                let _ =
                    writeln!(text, "  from the beginning, the middle and the end of the text: {}", thirds.join(", "));
                let forgotten: Vec<usize> = before
                    .iter()
                    .flat_map(|before| &before.right_ones)
                    .copied()
                    .filter(|one| !score.right_ones.contains(one))
                    .collect();
                if !forgotten.is_empty() {
                    let _ = writeln!(text, "  it was right in the one before: {}", list(&forgotten));
                }
                json.push(serde_json::json!({ "answer": path, "score": score, "forgotten": forgotten }));
                before = Some(score);
            }
            Ok(Answer { text, json, yes: true })
        }
    }
}

fn version(asked: Version) -> Result<Answer> {
    let patch = |patch: String| {
        if let Err(problem) = version::can_be_applied(&patch) {
            eprintln!("note: {problem:#}");
        }
        let json = serde_json::json!({ "same": patch.is_empty(), "patch": patch });
        Answer { yes: patch.is_empty(), text: patch, json: vec![json] }
    };
    match asked {
        Version::Keep { from, store, note, with_secrets } => {
            let place = store.store;
            match version::Store::new(&place).keep(&from, &note, with_secrets)? {
                Some(kept) => {
                    let folder = place.join(&kept.name);
                    let text = format!(
                        "{}  {}\nThe changes are in {}, and the way back in {}.",
                        kept.name,
                        kept.sha256,
                        folder.join("changes.patch").display(),
                        folder.join("go-back.patch").display()
                    );
                    Answer::new(text, &kept)
                }
                None => Answer::new(
                    "It is the same as the last version: nothing was kept.",
                    &serde_json::json!({ "same": true }),
                ),
            }
        }
        Version::List { store } => {
            let store = version::Store::new(store.store);
            let all: Vec<version::Version> =
                store.names()?.iter().map(|name| store.version(name)).collect::<Result<_>>()?;
            let line = |one: &version::Version| {
                format!("{}  {}  {}  {}\n", one.name, one.sha256.get(..12).unwrap_or_default(), one.kept, one.note)
            };
            let json = all.iter().map(serde_json::to_value).collect::<Result<_, _>>()?;
            Ok(Answer { text: all.iter().map(line).collect(), json, yes: true })
        }
        Version::Diff { from, to, store } => Ok(patch(version::Store::new(store.store).changes(&from, &to)?)),
        Version::Write { name, to, store } => {
            let written = version::Store::new(store.store).write(&name, &to)?;
            Answer::new(
                format!("{} is in {}, as it was kept. Nothing else was touched.", written.name, to.display()),
                &written,
            )
        }
        Version::Against { name, folder, store } => {
            Ok(patch(version::Store::new(store.store).against(&name, &folder)?))
        }
    }
}
