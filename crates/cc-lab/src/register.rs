//! The experiments that people have written, and what of them may not change once they are proposed.

use crate::Refused;
use anyhow::{Context, Result};
use lab_core::experiment::{Claude, Experiment, Role, Workload};
use lab_core::folder::{Folder, Kind};
use lab_core::lab::Lab;
use lab_core::private::sha256;
use lab_core::task::{Split, Task};
use lab_core::{ExperimentId, TaskId};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use toml::Value;

/// What may change at any time: words about it, that decide nothing.
const FREE: [&str; 5] = ["title", "owner", "impact", "risks", "rollback"];

/// An experiment, and the file where it is.
#[derive(Debug, Clone)]
pub struct Registered {
    /// What it says.
    pub experiment: Experiment,
    /// Its file.
    pub path: PathBuf,
    /// The SHA-256 of each part that is fixed when it is proposed, by its name: `decision`, `arm`, the files that an
    /// arm puts in place.
    ///
    /// Of `schedule` everything counts but `blocks`: to measure more is always allowed.
    pub fixed: BTreeMap<String, String>,
}

/// All the experiments of a lab.
#[derive(Debug, Default)]
pub struct Register {
    /// By their id.
    pub all: BTreeMap<ExperimentId, Registered>,
    /// The files that cannot be used, and why.
    pub problems: Vec<(PathBuf, String)>,
}

/// Whether it can be the name of an experiment, and so of a file and of a folder.
pub fn good_id(id: &str) -> bool {
    id.strip_prefix("EXP-").is_some_and(|rest| {
        !rest.is_empty() && rest.len() <= 60 && rest.bytes().all(|one| one.is_ascii_alphanumeric() || one == b'-')
    })
}

impl Register {
    /// Reads the folder `experiments/`.
    pub fn read(lab: &Lab) -> Result<Self> {
        let mut register = Self::default();
        let place = lab.experiments();
        let folder = match Folder::open(&place) {
            Ok(folder) => folder,
            Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => return Ok(register),
            Err(problem) => return Err(problem).with_context(|| place.display().to_string()),
        };
        for (name, kind) in folder.entries().with_context(|| place.display().to_string())? {
            if kind == Kind::Folder || Path::new(&name).extension().is_none_or(|end| end != "toml") {
                continue;
            }
            let path = place.join(&name);
            match read(&folder, &name, &path) {
                Ok(one) => {
                    let id = one.experiment.id.clone();
                    if let Some(first) = register.all.get(&id) {
                        let first = first.path.display();
                        register.problems.push((path, format!("{first} has the same id, {id}")));
                    } else {
                        register.all.insert(id, one);
                    }
                }
                Err(problem) => register.problems.push((path, format!("{problem:#}"))),
            }
        }
        Ok(register)
    }

    /// One of them.
    pub fn get(&self, id: &str) -> Result<&Registered> {
        self.all.get(&ExperimentId::from(id)).with_context(|| {
            let mut why = format!("there is no experiment `{id}`");
            for (path, problem) in &self.problems {
                why += &format!("\n{} cannot be read: {problem}", path.display());
            }
            why
        })
    }
}

fn read(folder: &Folder, name: &std::ffi::OsStr, path: &Path) -> Result<Registered> {
    let content = crate::files::read_open(folder.read(name)?)?;
    let text = String::from_utf8(content.bytes).context("it is not text")?;
    let experiment: Experiment = toml::from_str(&text)?;
    anyhow::ensure!(good_id(experiment.id.as_str()), "the id is `{}`, and they are like EXP-0001", experiment.id);
    let table: toml::Table = toml::from_str(&text)?;
    let mut fixed: BTreeMap<_, _> = table
        .into_iter()
        .filter(|(name, _)| !FREE.contains(&name.as_str()))
        .map(|(name, mut value)| {
            if let (true, Some(schedule)) = (name == "schedule", value.as_table_mut()) {
                schedule.remove("blocks");
            }
            (name, value)
        })
        // A schedule that only says how many blocks is the same as none.
        .filter(|(_, value)| value.as_table().is_none_or(|table| !table.is_empty()))
        .map(|(name, value)| (name, sha256(plain(&value).as_bytes())))
        .collect();
    for file in files(&experiment) {
        let print = match std::fs::File::open(folder.path().join(&file)).map_err(Into::into).and_then(hash) {
            Ok(print) => print,
            Err(_) => "it cannot be read".to_owned(),
        };
        fixed.insert(format!("the file {}", file.display()), print);
    }
    Ok(Registered { experiment, path: path.to_owned(), fixed })
}

/// The SHA-256 of a file of any size.
pub fn hash(mut file: std::fs::File) -> Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut hash = Sha256::new();
    let mut piece = vec![0; 1 << 16];
    loop {
        match file.read(&mut piece)? {
            0 => return Ok(lab_core::private::hex(&hash.finalize())),
            size => hash.update(&piece[..size]),
        }
    }
}

/// A value always in the same words, whatever the order and the spaces of its file.
fn plain(value: &Value) -> String {
    match value {
        Value::Table(fields) => {
            let sorted: BTreeMap<_, _> = fields.iter().collect();
            let all: Vec<_> = sorted.into_iter().map(|(name, value)| format!("{name:?}:{}", plain(value))).collect();
            format!("{{{}}}", all.join(","))
        }
        Value::Array(all) => format!("[{}]", all.iter().map(plain).collect::<Vec<_>>().join(",")),
        Value::String(text) => format!("{text:?}"),
        // Whoever writes 900 and whoever writes 900.0 mean the same.
        Value::Integer(number) => format!("{:?}", *number as f64),
        Value::Float(number) => format!("{number:?}"),
        Value::Boolean(_) | Value::Datetime(_) => value.to_string(),
    }
}

/// Everything that says how Claude Code is set up.
fn setups(experiment: &Experiment) -> impl Iterator<Item = &Claude> {
    let common = experiment.workload.claude();
    let levels = experiment.factors.iter().flat_map(|factor| &factor.levels);
    common.into_iter().chain(experiment.arms.iter().chain(levels).map(|arm| &arm.claude))
}

/// The files that it uses, from where it is.
fn files(experiment: &Experiment) -> BTreeSet<PathBuf> {
    setups(experiment)
        .flat_map(|claude| claude.files.values().chain(&claude.mcp_config).chain(&claude.simulate).cloned())
        .chain(experiment.workload.simulate().cloned())
        .collect()
}

/// The tasks of a lab, by their id, and the folders that are not a good one.
pub fn tasks(lab: &Lab) -> (BTreeMap<TaskId, Task>, Vec<(PathBuf, String)>) {
    let (mut found, mut problems) = (BTreeMap::new(), Vec::new());
    for place in lab.fixtures() {
        let entries = match std::fs::read_dir(&place) {
            Ok(entries) => entries,
            Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => continue,
            Err(problem) => {
                problems.push((place, problem.to_string()));
                continue;
            }
        };
        let mut folders: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
        folders.sort();
        for folder in folders.into_iter().filter(|folder| folder.join("task.toml").is_file()) {
            match Task::read(&folder) {
                Ok(task) => match found.entry(task.id.clone()) {
                    std::collections::btree_map::Entry::Vacant(free) => _ = free.insert(task),
                    std::collections::btree_map::Entry::Occupied(_) => {
                        problems.push((folder, format!("another task is called {} too", task.id)));
                    }
                },
                Err(problem) => problems.push((folder, problem.to_string())),
            }
        }
    }
    (found, problems)
}

/// What is wrong with an experiment, and what whoever wrote it should know.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Checked {
    /// It cannot run, or its answer would be worth nothing.
    pub problems: Vec<String>,
    /// It can run, and somebody will ask.
    pub notes: Vec<String>,
}

/// Looks at an experiment with the lab around it.
pub fn check(one: &Registered, tasks: &BTreeMap<TaskId, Task>) -> Checked {
    let experiment = &one.experiment;
    let mut found = Checked { problems: experiment.problems(), notes: Vec::new() };
    if one.path.file_stem().is_none_or(|name| !name.to_string_lossy().starts_with(experiment.id.as_str())) {
        found.problems.push(format!("the name of its file does not begin with {}", experiment.id));
    }
    for (name, print) in &one.fixed {
        if print == "it cannot be read" {
            found.problems.push(format!("{name} cannot be read"));
        }
    }
    if let Err(problem) = lab_stats::design::arms(experiment) {
        found.problems.push(problem.to_string());
    }
    let metrics = &experiment.metrics;
    if metrics.more_is_better.is_none() && lab_stats::compare::more_is_better(&metrics.primary).is_none() {
        found.problems.push(format!("nobody says whether more of `{}` is better: `more_is_better`", metrics.primary));
    }
    for fixed in ["claude.model", "claude.effort", "claude"] {
        if experiment.varies.iter().any(|name| name == fixed) {
            found.problems.push(format!("`varies` has `{fixed}`, and model and effort are the same in every arm"));
        }
    }
    if experiment.risks.is_empty() {
        found.notes.push("it says no risk".to_owned());
    }
    match &experiment.workload {
        Workload::Claude { tasks: wanted, .. } => of_claude(experiment, wanted, tasks, &mut found),
        Workload::Long { tasks: wanted, .. } => {
            of_claude(experiment, wanted, tasks, &mut found);
            found.notes.push(
                "it is about a session and not about a task, so by itself it cannot be adopted: what it finds has to be \
                 confirmed by an experiment of kind `claude`"
                    .to_owned(),
            );
        }
        _ => found.notes.push(
            "it runs no task, so by itself it cannot be adopted: what it finds has to be confirmed by an experiment \
             of kind `claude`"
                .to_owned(),
        ),
    }
    found
}

fn of_claude(experiment: &Experiment, wanted: &[TaskId], tasks: &BTreeMap<TaskId, Task>, found: &mut Checked) {
    let mut known = Vec::new();
    for id in wanted {
        match tasks.get(id) {
            Some(task) => known.push(task),
            None => found.problems.push(format!("there is no task `{id}` in the fixtures")),
        }
    }
    if known.len() == wanted.len() && !known.iter().any(|task| task.split == Split::Reserved) {
        found.notes.push("none of its tasks is reserved, and nothing is adopted without a run over those".to_owned());
    }
    for check in &experiment.decision.critical_checks {
        if !known.is_empty() && !known.iter().any(|task| task.checks.iter().any(|one| one.name == *check)) {
            found.problems.push(format!("no task has the critical check `{check}`"));
        }
    }
}

/// Which arm is the baseline, and which ones are proposed instead. The arm of how things are today is in neither.
pub fn arms(experiment: &Experiment) -> Result<(String, Vec<String>)> {
    let arms = lab_stats::design::arms(experiment)?;
    let named = |role| arms.iter().filter(move |one| one.arm.role == role).map(|one| one.arm.name.clone());
    let baseline = named(Role::Baseline).next().context("it has no baseline")?;
    Ok((baseline, named(Role::Candidate).collect()))
}

/// What a new experiment begins with.
#[derive(Debug, Clone, clap::Args)]
pub struct New {
    /// What it is about, in one line.
    #[arg(long)]
    title: String,
    /// The line of research.
    #[arg(long, value_parser = word::<lab_core::experiment::Line>)]
    line: String,
    /// What you expect, and why.
    #[arg(long, default_value = "")]
    hypothesis: String,
    /// How much it could take off the time to verified completion: `low`, `medium` or `high`.
    #[arg(long, value_parser = word::<lab_core::experiment::Level>)]
    impact: String,
    /// Who answers for it.
    #[arg(long)]
    owner: String,
    /// Begin with the workload, the arms and the thresholds of another one, such as one that was rejected.
    #[arg(long, value_name = "EXP", conflicts_with_all = ["command", "tasks"])]
    from: Option<String>,
    /// Which tasks Claude Code gets.
    #[arg(long, value_delimiter = ',', value_name = "TASKS", conflicts_with = "command")]
    tasks: Vec<String>,
    /// The program that runs, and its arguments. `{name}` is what each arm says that `name` is.
    #[arg(last = true, value_name = "COMMAND")]
    command: Vec<String>,
}

/// A word that a type of ours knows.
fn word<T: serde::de::DeserializeOwned>(text: &str) -> Result<String, String> {
    serde_json::from_value::<T>(text.into()).map(|_| text.to_owned()).map_err(|problem| problem.to_string())
}

/// Writes a new experiment with the next free number, and says where.
pub fn write_new(lab: &Lab, new: &New) -> Result<(ExperimentId, PathBuf)> {
    let register = Register::read(lab)?;
    let mut table: toml::Table = match &new.from {
        None => toml::Table::new(),
        Some(from) => toml::from_str(&std::fs::read_to_string(&register.get(from)?.path)?)?,
    };
    let number = next_number(lab, &register);
    let id = ExperimentId::new(format!("EXP-{number:04}"));
    let head = [
        ("id", id.as_str()),
        ("title", &new.title),
        ("line", &new.line),
        ("hypothesis", &new.hypothesis),
        ("impact", &new.impact),
        ("owner", &new.owner),
    ];
    for (name, _) in head {
        table.remove(name);
    }
    let quoted = |text: &str| Value::from(text).to_string();
    let mut text = String::from(
        "# What we want to know. Until it is proposed all of it can change. After that, only the words can.\n",
    );
    for (name, value) in head {
        text += &format!("{name} = {}\n", quoted(value));
    }
    if new.from.is_some() {
        text += &format!("# From {}. Say what is different now.\n", new.from.as_deref().unwrap_or_default());
        text += &toml::to_string(&table)?;
    } else {
        text += BEFORE_WORKLOAD;
        if new.command.is_empty() {
            let tasks: Vec<_> = new.tasks.iter().map(|task| quoted(task)).collect();
            text += &format!(
                "[workload]\nkind = \"claude\"\ntasks = [{}]\n# The same in every arm. The whole name of the model: a \
                 short one can mean another tomorrow. And what it may do\n# without asking, because nobody is there to \
                 answer.\n# claude = {{ model = \"claude-…\", effort = \"…\", permission_mode = \"…\", \
                 setting_sources = [\"project\"] }}\n",
                tasks.join(", ")
            );
        } else {
            let words: Vec<_> = new.command.iter().map(|word| quoted(word)).collect();
            text += &format!("[workload]\nkind = \"command\"\ncommand = [{}]\n", words.join(", "));
        }
        text += &AFTER_WORKLOAD.replace("PRIMARY", if new.command.is_empty() { "tvc_ms" } else { "wall_ms" });
        text += if new.command.is_empty() { ARMS_OF_CLAUDE } else { ARMS };
    }
    let path = lab.experiments().join(format!("{id}.toml"));
    std::fs::create_dir_all(lab.experiments())?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .with_context(|| path.display().to_string())?;
    std::io::Write::write_all(&mut file, text.as_bytes())?;
    Ok((id, path))
}

/// The one after the highest that was ever used, also if its file is not there any more.
fn next_number(lab: &Lab, register: &Register) -> u32 {
    let entries = |folder| std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.file_name());
    let names =
        entries(lab.experiments()).chain(entries(lab.decisions())).map(|name| name.to_string_lossy().into_owned());
    let ids = register.all.keys().map(|id| id.to_string());
    let number = |name: String| {
        let digits: String = name.strip_prefix("EXP-")?.chars().take_while(char::is_ascii_digit).collect();
        digits.parse::<u32>().ok()
    };
    names.chain(ids).filter_map(number).max().unwrap_or(0).saturating_add(1)
}

const BEFORE_WORKLOAD: &str = "\
# What could go wrong if it were adopted.
risks = []
# How to go back, once adopted.
rollback = \"\"

";

const AFTER_WORKLOAD: &str = "
[metrics]
primary = \"PRIMARY\"

# What would convince us. It is fixed before the first run.
[decision]
# How much better, as a part of the baseline, to be worth keeping the change. It is no goal. With 0 any improvement that
# is sure is enough, and what changes nothing ends as \"not enough to tell\".
min_improvement = 0.05
quality_margin = 0.05
max_cost_ratio = 1.1
confidence = 0.95
critical_checks = []

[schedule]
blocks = 10
";

const ARMS: &str = "
[[arm]]
name = \"A\"
role = \"baseline\"

[[arm]]
name = \"C\"
";

const ARMS_OF_CLAUDE: &str = "
# A standard installation, with hardly any configuration.
[[arm]]
name = \"A\"
role = \"baseline\"

# How things are here today.
[[arm]]
name = \"B\"
role = \"current\"
claude = { setting_sources = [\"user\", \"project\", \"local\"] }

# What you propose.
[[arm]]
name = \"C\"
";

/// Refuses an experiment that cannot run.
pub fn must_be_good(one: &Registered, tasks: &BTreeMap<TaskId, Task>, refused: &str) -> Result<(), Refused> {
    Refused::unless_empty(refused, check(one, tasks).problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = r#"
        id = "EXP-0007"
        title = "t"
        line = "terminal"
        hypothesis = "h"
        impact = "low"
        owner = "ada"
        risks = ["none that we know"]
        rollback = "r"
        workload = { kind = "command", command = ["true"] }
        metrics = { primary = "wall_ms" }
        schedule = { blocks = 5, timeout_s = 60 }
        [decision]
        min_improvement = 0.1
        [[arm]]
        name = "A"
        role = "baseline"
        [[arm]]
        name = "C"
    "#;

    fn lab(text: &str) -> (tempfile::TempDir, Lab) {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir(folder.path().join("experiments")).unwrap();
        std::fs::write(folder.path().join("experiments/EXP-0007.toml"), text).unwrap();
        let lab = Lab::open(folder.path()).unwrap();
        (folder, lab)
    }

    fn fixed(text: &str) -> BTreeMap<String, String> {
        let (_folder, lab) = lab(text);
        Register::read(&lab).unwrap().get("EXP-0007").unwrap().fixed.clone()
    }

    #[test]
    fn words_and_blocks_may_change_and_thresholds_may_not() {
        let before = fixed(TEXT);
        for (from, to) in [
            ("title = \"t\"", "# why\ntitle = \"better\""),
            ("blocks = 5", "blocks = 50"),
            ("timeout_s = 60", "timeout_s = 60.0"),
            ("owner = \"ada\"", "owner = \"grace\""),
        ] {
            assert_eq!(fixed(&TEXT.replace(from, to)), before, "{to}");
        }
        for (part, from, to) in [
            ("decision", "0.1", "0.01"),
            ("metrics", "wall_ms", "user_ms"),
            ("schedule", "timeout_s = 60", "timeout_s = 61"),
            ("hypothesis", "\"h\"", "\"H\""),
            ("arm", "name = \"C\"", "name = \"C\"\nenv = { A = \"1\" }"),
        ] {
            let after = fixed(&TEXT.replace(from, to));
            let changed: Vec<_> = before.keys().filter(|name| before[*name] != after[*name]).collect();
            assert_eq!(changed, [part]);
        }
    }

    #[test]
    fn a_file_that_an_arm_uses_is_part_of_it() {
        let text = TEXT.to_owned() + "claude = { files = { \"CLAUDE.md\" = \"short.md\" } }\n";
        let (folder, lab) = lab(&text);
        let print = || Register::read(&lab).unwrap().all[&"EXP-0007".into()].fixed["the file short.md"].clone();
        let one = Register::read(&lab).unwrap().all[&"EXP-0007".into()].clone();
        assert!(check(&one, &BTreeMap::new()).problems.iter().any(|one| one.contains("short.md cannot be read")));
        std::fs::write(folder.path().join("experiments/short.md"), "Be brief.").unwrap();
        let before = print();
        std::fs::write(folder.path().join("experiments/short.md"), "Be long.").unwrap();
        assert_ne!(print(), before);
    }

    #[test]
    fn a_broken_or_repeated_file_does_not_hide_the_others() {
        let (folder, lab) = lab(TEXT);
        std::fs::write(folder.path().join("experiments/z.toml"), TEXT).unwrap();
        std::fs::write(folder.path().join("experiments/a.toml"), "id = ").unwrap();
        std::fs::write(folder.path().join("experiments/b.toml"), TEXT.replace("EXP-0007", "EXP-../x")).unwrap();
        let register = Register::read(&lab).unwrap();
        assert_eq!((register.all.len(), register.problems.len()), (1, 3));
        assert!(format!("{:#}", register.get("EXP-1").unwrap_err()).contains("a.toml cannot be read"));
    }

    #[test]
    fn new_ones_take_the_next_number_and_say_what_is_missing() {
        let (folder, lab) = lab(TEXT);
        std::fs::create_dir_all(folder.path().join("decisions/EXP-0011")).unwrap();
        let new = |from: Option<&str>, command: &[&str], tasks: &[&str]| New {
            title: "a \"new\" one".into(),
            line: "prompts".into(),
            hypothesis: String::new(),
            impact: "high".into(),
            owner: "ada".into(),
            from: from.map(str::to_owned),
            tasks: tasks.iter().map(|one| (*one).to_owned()).collect(),
            command: command.iter().map(|one| (*one).to_owned()).collect(),
        };
        for (number, from, command, tasks, problems) in [
            (12, None, vec!["true"], vec![], vec!["`hypothesis` is empty", "`rollback` is empty"]),
            (13, Some("EXP-0007"), vec![], vec![], vec!["`hypothesis` is empty"]),
            (
                14,
                None,
                vec![],
                vec!["EP-01"],
                vec![
                    "`hypothesis` is empty",
                    "`rollback` is empty",
                    "nobody says which model",
                    "nobody says which effort",
                ],
            ),
        ] {
            let (id, _) = write_new(&lab, &new(from, &command, &tasks)).unwrap();
            assert_eq!(id.as_str(), format!("EXP-{number:04}"));
            let register = Register::read(&lab).unwrap();
            let one = register.get(id.as_str()).unwrap();
            assert_eq!(one.experiment.title, "a \"new\" one");
            let found = one.experiment.problems();
            assert_eq!(found.len(), problems.len(), "{found:?}");
            assert!(found.iter().zip(&problems).all(|(one, start)| one.starts_with(start)), "{found:?}");
        }
    }
}
