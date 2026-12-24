//! Whether a task is good for measuring.
//!
//! A task that passes before anybody works, or that nobody can pass, says nothing about anybody. So its beginning has to
//! fail its checks, and with its reference they have to pass, each time in a fresh copy. And what Claude Code gets has
//! nothing of what is hidden from it.

use crate::claude::servers::Servers;
use crate::copy::{Copy, Places, Prepared, files_in, hidden_files};
use crate::files::{self, Scratch};
use crate::git;
use crate::own_lab::OwnLab;
use crate::program::{How, tail_of};
use crate::stop::Stop;
use crate::verify::{Place, Verdict, verify};
use anyhow::{Context, Result};
use lab_core::private::sha256;
use lab_core::task::{Start, Task};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// The longest that a task or one of its programs may take: a day.
const LONGEST_S: f64 = 86_400.0;
/// A prompt longer than this is a document, and it should be a file of the beginning.
const LONGEST_PROMPT: u64 = 200_000;
/// A hidden file that is smaller than this is like many others, so nobody learns anything from its twin.
const TELLS_SOMETHING: u64 = 32;
/// What tools leave behind. In a beginning it is a mistake of whoever made it.
const LEFT_BEHIND: [&str; 7] = ["target", "node_modules", "__pycache__", ".venv", ".pytest_cache", ".gradle", ".idea"];

/// What to do with each task.
#[derive(Debug, Clone, Copy)]
pub struct Looks {
    /// Look at the beginning alone.
    pub beginning: bool,
    /// Look at the beginning with the reference.
    pub reference: bool,
    /// How many times the reference has to pass, each in a copy of its own: checks that fail now and then are useless.
    pub repeat: u32,
    /// Leave the copies there, for somebody to look at them.
    pub keep: bool,
}

/// What we found out about a task.
#[derive(Debug, Serialize)]
pub struct Report {
    /// Its id, or its folder if it cannot be read.
    pub task: String,
    /// Where it is.
    pub folder: PathBuf,
    /// Whether it is good for measuring.
    pub ok: bool,
    /// Why it is not.
    pub problems: Vec<String>,
    /// What does not forbid to use it, and somebody should look at.
    pub warnings: Vec<String>,
    /// What the checks say of the beginning.
    pub beginning: Vec<Verdict>,
    /// What they say with the reference, each time.
    pub reference: Vec<Vec<Verdict>>,
    /// The copies that were left there.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<PathBuf>,
}

/// Looks at one task. An error is that we could not look.
pub fn check(folder: &Path, how: Looks, places: &Places, stop: &Stop) -> Result<Report> {
    let mut report = Report {
        task: folder.display().to_string(),
        folder: folder.to_owned(),
        ok: false,
        problems: Vec::new(),
        warnings: Vec::new(),
        beginning: Vec::new(),
        reference: Vec::new(),
        kept: Vec::new(),
    };
    let task = match Task::read(folder) {
        Ok(task) => task,
        Err(problem) => {
            report.problems.push(problem.to_string());
            return Ok(report);
        }
    };
    report.task = task.id.to_string();
    read(&task, &mut report)?;
    // With something wrong in its files, what its programs say means nothing.
    if report.problems.is_empty() && how.beginning {
        report.beginning = look(&task, None, how.keep, places, &mut report, stop)?.unwrap_or_default();
        let clean = report.problems.is_empty();
        if clean && !report.beginning.is_empty() && report.beginning.iter().all(|verdict| verdict.passed) {
            report.problems.push("the beginning passes every check, so there is nothing to do".to_owned());
        }
    }
    if report.problems.is_empty()
        && how.reference
        && let Some(reference) = &task.reference
    {
        for _ in 0..how.repeat.max(1) {
            let reference = task.folder.join(reference);
            let Some(verdicts) = look(&task, Some(&reference), how.keep, places, &mut report, stop)? else { break };
            for failed in verdicts.iter().filter(|verdict| !verdict.passed) {
                if let Some(how) = &failed.how {
                    let end = tail_of(&failed.said, 4_000);
                    let what = format!("with the reference, the check `{}` {how}:\n{}", failed.check, end.trim_end());
                    report.problems.push(what.trim_end_matches([':', '\n']).to_owned());
                }
            }
            speed(&task, &verdicts, &mut report.warnings);
            report.reference.push(verdicts);
            if !report.problems.is_empty() {
                break;
            }
        }
    }
    report.warnings.dedup();
    report.ok = report.problems.is_empty();
    Ok(report)
}

/// One copy and what the checks say of it. Nothing if it could not be made, and then the report says why.
fn look(
    task: &Task,
    reference: Option<&Path>,
    keep: bool,
    places: &Places,
    report: &mut Report,
    stop: &Stop,
) -> Result<Option<Vec<Verdict>>> {
    let own = OwnLab::new(places)?;
    let mut env = BTreeMap::new();
    own.say_alone(&mut env);
    let said: Scratch = places.scratch()?;
    let log = said.path().join("setup.txt");
    let mut copy = match Copy::prepare(task, &BTreeMap::new(), &env, places, &log, stop) {
        Ok(Prepared::Ready(copy)) => copy,
        Ok(Prepared::Failed(why)) => {
            report.problems.push(format!("{why}:\n{}", tail_of(&log, 4_000).trim_end()));
            return Ok(None);
        }
        Err(problem) => {
            report.problems.push(format!("the beginning cannot be prepared: {problem:#}"));
            return Ok(None);
        }
    };
    if keep {
        copy.keep();
        report.kept.push(copy.work.clone());
    }
    if reference.is_none() {
        shown(task, &copy, report)?;
        match Servers::of(task, &copy.work, None, said.path()) {
            Err(problem) => report.problems.push(format!("the servers of the task: {problem:#}")),
            Ok(None) if copy.work.join(".mcp.json").exists() => report.warnings.push(
                "the beginning has a .mcp.json that not every setup reads: with `servers = \".mcp.json\"` Claude Code gets it"
                    .to_owned(),
            ),
            Ok(_) => {}
        }
        for repository in copy.repositories.keys() {
            let left = git::changed(&copy.work.join(repository), stop)?;
            if !left.is_empty() {
                let some: Vec<_> = left.iter().take(5).map(String::as_str).collect();
                report.warnings.push(format!(
                    "the setup leaves {} changes that Claude Code will see as not committed, such as {}: \
                     put them in a .gitignore",
                    left.len(),
                    some.join(", ")
                ));
            }
        }
    }
    if let Some(reference) = reference
        && let Err(problem) = git::apply(&copy.work, reference, stop)
    {
        report.problems.push(format!("the reference is not a patch over the beginning: {problem:#}"));
        return Ok(None);
    }
    let verdicts = verify(task, &Place::of(&copy, &env, said.path(), ""), None, stop, |_, _| ())?;
    if verdicts.iter().any(|verdict| verdict.how == Some(How::Stopped)) || stop.asked() {
        anyhow::bail!("stopped");
    }
    let when = if reference.is_some() { "with the reference" } else { "in the beginning" };
    for verdict in &verdicts {
        if let Some(problem) = &verdict.problem {
            report.problems.push(format!("{when}, the check `{}` says nothing: {problem}", verdict.check));
        }
        if verdict.how == Some(How::TooMuchOutput) {
            report.problems.push(format!("{when}, the check `{}` {}", verdict.check, How::TooMuchOutput));
        }
        if reference.is_none() && verdict.how == Some(How::TimedOut) {
            report.warnings.push(format!("the check `{}` fails in the beginning only for want of time", verdict.check));
        }
        // A shell that does not find a program says 127, and then the work has nothing to do with it.
        if reference.is_none() && verdict.how == Some(How::Exited(127)) {
            let end = tail_of(&verdict.said, 300);
            report.warnings.push(format!(
                "the check `{}` ends with 127 in the beginning, as when a program is not installed: {}",
                verdict.check,
                end.trim()
            ));
        }
    }
    // The reference that changes a hidden file proves nothing with that part.
    if reference.is_some() {
        let changed: BTreeSet<_> = verdicts.iter().flat_map(|verdict| &verdict.replaced).collect();
        for path in changed {
            report.warnings.push(format!("the reference changes {}, and the hidden one replaces it", path.display()));
        }
    }
    Ok(Some(verdicts))
}

/// What can be seen without running anything.
fn read(task: &Task, report: &mut Report) -> Result<()> {
    let folder = &task.folder;
    let problems = &mut report.problems;
    let warnings = &mut report.warnings;

    let prompt = match task.prompt() {
        Ok(prompt) => prompt,
        Err(problem) => {
            problems.push(problem.to_string());
            String::new()
        }
    };
    if problems.is_empty() && prompt.trim().is_empty() {
        problems.push(format!("{} is empty", task.prompt.display()));
    }
    if prompt.len() as u64 > LONGEST_PROMPT {
        problems.push(format!("the prompt has {} bytes: put what is long in a file of the beginning", prompt.len()));
    }

    let limit = |problems: &mut Vec<String>, name: String, seconds: f64| {
        if !(seconds.is_finite() && seconds > 0.0 && seconds <= LONGEST_S) {
            problems.push(format!("{name} has {seconds} seconds, and it goes from more than nothing to a day"));
        }
    };
    limit(problems, "the task".to_owned(), task.timeout_s);
    for step in &task.setup {
        limit(problems, format!("`{}` of the setup", step.command.join(" ")), step.timeout_s);
    }
    for check in &task.checks {
        limit(problems, format!("the check `{}`", check.name), check.timeout_s);
        if check.name.trim().is_empty() {
            problems.push("a check has no name".to_owned());
        }
    }

    match &task.reference {
        None => problems.push("it has no `reference`, so nobody knows whether its checks can pass".to_owned()),
        Some(reference) => match fs::read(folder.join(reference)) {
            Ok(patch) if patch.iter().all(u8::is_ascii_whitespace) => {
                problems.push(format!("{} is empty", reference.display()));
            }
            Ok(_) => {}
            Err(problem) => problems.push(format!("{}: {problem}", reference.display())),
        },
    }

    let mut hidden = Vec::new();
    for check in &task.checks {
        let Some(path) = &check.hidden else { continue };
        let whole = folder.join(path);
        if path.as_os_str().is_empty() || path == Path::new(".") {
            problems.push(format!("the check `{}` hides the whole task", check.name));
        } else if !whole.is_dir() {
            problems.push(format!("the check `{}` hides {}, which is not a folder", check.name, path.display()));
        } else if let Err(problem) = files_in(&whole).map(|files| {
            if files.is_empty() {
                problems.push(format!("the check `{}` hides {}, which is empty", check.name, path.display()));
            }
        }) {
            problems.push(problem.to_string());
        }
        hidden.push(path.clone());
        if let Some(name) = path.to_str().filter(|name| name.len() > 3 && prompt.contains(&format!("{name}/"))) {
            warnings.push(format!("the prompt talks about `{name}/`, where hidden files are"));
        }
    }
    if hidden.is_empty() {
        warnings.push("no check has hidden files: Claude Code sees everything that decides".to_owned());
    }

    for start in &task.start {
        let Start::Folder { path, .. } = start else { continue };
        let whole = folder.join(path);
        if !whole.is_dir() {
            problems.push(format!("the work begins in {}, which is not a folder", path.display()));
            continue;
        }
        let private = hidden.iter().chain(&task.reference).chain([&task.prompt]).map(PathBuf::as_path);
        for private in private.chain([Path::new("task.toml")]) {
            if folder.join(private).starts_with(&whole) {
                problems.push(format!("{} is inside of {}, that Claude Code gets", private.display(), path.display()));
            }
        }
        for entry in files::walk(&whole)? {
            let name = entry.path.file_name().unwrap_or_default().to_string_lossy();
            if entry.is.is_dir() && LEFT_BEHIND.contains(&name.as_ref()) {
                problems.push(format!("{} is what a tool left behind", path.join(&entry.path).display()));
            }
        }
    }
    Ok(())
}

/// Whether the copy that Claude Code gets has something of what is hidden.
fn shown(task: &Task, copy: &Copy, report: &mut Report) -> Result<()> {
    let mut secret: BTreeMap<String, PathBuf> = BTreeMap::new();
    let hidden = hidden_files(task)?.into_values().flatten();
    for path in hidden.chain(task.reference.iter().map(|path| task.folder.join(path))) {
        let bytes = fs::read(&path).with_context(|| format!("{} cannot be read", path.display()))?;
        if bytes.len() as u64 >= TELLS_SOMETHING {
            secret.insert(sha256(&bytes), path);
        }
    }
    let sizes: BTreeSet<u64> = secret.values().filter_map(|path| Some(fs::metadata(path).ok()?.len())).collect();
    for entry in files::walk(&copy.work)? {
        if !entry.is.is_file() || !sizes.contains(&entry.is.len()) {
            continue;
        }
        let Some(twin) = files::fingerprint(&copy.work.join(&entry.path)).and_then(|print| secret.get(&print)) else {
            continue;
        };
        let twin = twin.strip_prefix(&task.folder).unwrap_or(twin).display();
        report.problems.push(format!("Claude Code gets {}, which is the hidden {twin}", entry.path.display()));
    }
    Ok(())
}

/// Checks that need nearly all their time fail on the first bad day.
fn speed(task: &Task, verdicts: &[Verdict], warnings: &mut Vec<String>) {
    for (verdict, check) in verdicts.iter().zip(&task.checks) {
        if verdict.passed && verdict.took_ms > check.timeout_s * 1e3 / 2.0 {
            warnings.push(format!(
                "the check `{}` needs {:.0} s of its {:.0} with the reference",
                check.name,
                verdict.took_ms / 1e3,
                check.timeout_s
            ));
        }
    }
    let all: f64 = verdicts.iter().map(|verdict| verdict.took_ms / 1e3).sum();
    if all > task.timeout_s / 2.0 {
        warnings.push(format!("the checks alone need {all:.0} s of the {:.0} that the task has", task.timeout_s));
    }
}

impl std::fmt::Display for Report {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", if self.ok { "good" } else { "BAD " }, self.task)?;
        let time = |verdicts: &[Verdict]| {
            let all: f64 = verdicts.iter().map(|verdict| verdict.took_ms / 1e3).sum();
            format!("{all:.1} s")
        };
        if !self.beginning.is_empty() {
            let failed: Vec<_> =
                self.beginning.iter().filter(|one| !one.passed).map(|one| one.check.as_str()).collect();
            let of = self.beginning.len();
            let names = failed.join(", ");
            write!(f, "\n  beginning: fails {} of {of} ({names}), {}", failed.len(), time(&self.beginning))?;
        }
        for verdicts in &self.reference {
            let passed = verdicts.iter().filter(|verdict| verdict.passed).count();
            write!(f, "\n  reference: passes {passed} of {}, {}", verdicts.len(), time(verdicts))?;
        }
        for (what, texts) in [("problem", &self.problems), ("warning", &self.warnings)] {
            for text in texts {
                write!(f, "\n  {what}: {}", text.replace('\n', "\n    "))?;
            }
        }
        for path in &self.kept {
            write!(f, "\n  left in {}", path.display())?;
        }
        Ok(())
    }
}
