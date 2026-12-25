//! Where the experiments and the suites of a lab are, and one of them with all that it needs.

use crate::claude::plugins::{self, Plugin};
use crate::tasks;
use anyhow::{Context, Result, bail};
use lab_core::experiment::{Claude, Experiment, Workload};
use lab_core::lab::Lab;
use lab_core::run::Dataset;
use lab_core::task::{Split, Task};
use lab_stats::design::Combination;
use serde::Deserialize;
use std::path::{Path, PathBuf};

/// Several experiments that go together, one after another. `suites/NAME.toml` has one.
#[derive(Debug, Clone, PartialEq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Suite {
    /// Its name, such as `B01`.
    pub id: String,
    /// What it is about, in one line.
    pub title: String,
    /// The experiments, by their ids, in the order in which they run.
    pub experiments: Vec<String>,
}

/// What is looked at in a file to know whether it is an experiment, and what it says by itself.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Peek {
    id: Option<String>,
    hypothesis: Option<String>,
    schedule: Said,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Said {
    timeout_s: Option<f64>,
}

/// An experiment with all that it needs to run.
#[derive(Debug, Clone)]
pub struct Loaded {
    /// What somebody wrote.
    pub experiment: Experiment,
    /// The folder where it is. The files that it names are from there.
    pub folder: PathBuf,
    /// Its arms, or the combinations of its factors.
    pub arms: Vec<Combination>,
    /// Its tasks, in its order. None if it is not about Claude Code.
    pub tasks: Vec<Task>,
    /// The time that it says for a run. If it does not, that of the task counts.
    pub timeout_s: Option<f64>,
    /// The folders of `plugins` in `lab.toml`.
    pub plugins: Vec<PathBuf>,
}

/// The files with an experiment, in order. Only those right in `experiments/`, where `cc-report` and `cc-lab` look too:
/// what is further inside belongs to one of them.
pub fn files(lab: &Lab) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    toml_files(&lab.experiments(), &mut found)?;
    found.retain(|path| peek(path).is_some_and(|peek| peek.hypothesis.is_some()));
    Ok(found)
}

fn peek(path: &Path) -> Option<Peek> {
    // One that cannot be read is shown only if its name says that it is one.
    let named = path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("EXP-"));
    let broken = || named.then(|| Peek { hypothesis: Some(String::new()), ..Peek::default() });
    lab_core::read_toml(path).ok().or_else(broken)
}

fn toml_files(folder: &Path, found: &mut Vec<PathBuf>) -> Result<()> {
    if !folder.is_dir() {
        return Ok(());
    }
    let read = std::fs::read_dir(folder).with_context(|| format!("{} cannot be read", folder.display()))?;
    let mut inside = read.map(|entry| Ok(entry?.path())).collect::<std::io::Result<Vec<_>>>()?;
    inside.sort();
    let is_one = |path: &PathBuf| path.extension().is_some_and(|extension| extension == "toml") && path.is_file();
    found.extend(inside.into_iter().filter(is_one));
    Ok(())
}

/// The suites of the lab, each with its file.
pub fn suites(lab: &Lab) -> Result<Vec<(PathBuf, Suite)>> {
    let mut found = Vec::new();
    toml_files(&lab.suites(), &mut found)?;
    found.into_iter().map(|path| Ok((path.clone(), lab_core::read_toml(&path)?))).collect()
}

/// What somebody means: the file of an experiment, its id, or a suite, which can have several.
pub fn meant(lab: &Lab, said: &str) -> Result<Vec<PathBuf>> {
    let path = Path::new(said);
    if path.is_file() {
        return Ok(vec![path.canonicalize()?]);
    }
    let all = files(lab)?;
    let with_id = |id: &str| -> Result<Option<PathBuf>> {
        let mut same = all.iter().filter(|path| peek(path).and_then(|peek| peek.id).as_deref() == Some(id));
        match (same.next(), same.next()) {
            (Some(one), Some(other)) => bail!("two experiments are {id}: {} and {}", one.display(), other.display()),
            (one, _) => Ok(one.cloned()),
        }
    };
    if let Some(one) = with_id(said)? {
        return Ok(vec![one]);
    }
    let suites = suites(lab)?;
    let Some((_, suite)) = suites.iter().find(|(_, suite)| suite.id == said) else {
        bail!("there is no experiment or suite {said}. `cc-bench list` says which there are");
    };
    let find = |id: &String| with_id(id)?.with_context(|| format!("the suite {said} wants {id}, which is not there"));
    suite.experiments.iter().map(find).collect()
}

impl Loaded {
    /// Reads an experiment and its tasks. If it cannot run as it is written, the error says all that is wrong.
    pub fn read(lab: &Lab, path: &Path) -> Result<Self> {
        let experiment: Experiment = lab_core::read_toml(path)?;
        let mut problems = experiment.problems();
        if !problems.is_empty() {
            bail!("{} cannot run:\n  {}", experiment.id, problems.join("\n  "));
        }
        let arms = lab_stats::design::arms(&experiment)?;
        let folder = path.parent().unwrap_or(Path::new(".")).to_owned();
        let timeout_s = peek(path).and_then(|peek| peek.schedule.timeout_s);
        let tasks = match &experiment.workload {
            Workload::Claude { tasks, .. } => tasks.iter().map(|id| tasks::find(lab, id)).collect::<Result<_>>()?,
            _ => Vec::new(),
        };
        let loaded = Self { experiment, folder, arms, tasks, timeout_s, plugins: lab.plugins() };
        loaded.files_are_there(&mut problems);
        if let Workload::Long { tasks, .. } = &loaded.experiment.workload {
            for task in tasks.iter().filter_map(|id| tasks::find(lab, id).ok()) {
                // Its Claude Code is there before any piece, and gets its servers when it starts.
                if task.servers.is_some() {
                    problems.push(format!("{} brings MCP servers, and a long session cannot have them", task.id));
                }
                if task.split == Split::Reserved {
                    problems.push(format!("{} is reserved, and nobody can leave it out of a long session", task.id));
                }
            }
        }
        if !problems.is_empty() {
            bail!("{} cannot run:\n  {}", loaded.experiment.id, problems.join("\n  "));
        }
        loaded.dataset()?;
        Ok(loaded)
    }

    /// How an arm sets up Claude Code, with what all of them have in common, and with whole paths.
    pub fn claude(&self, arm: usize) -> Claude {
        let common = self.experiment.workload.claude().cloned().unwrap_or_default();
        let mut claude = common.with(&self.arms[arm].arm.claude);
        let whole = |path: &mut PathBuf| *path = self.folder.join(&*path);
        claude.files.values_mut().for_each(whole);
        claude.mcp_config.iter_mut().for_each(whole);
        claude.simulate.iter_mut().for_each(whole);
        claude.sdk.iter_mut().map(|sdk| &mut sdk.folder).for_each(whole);
        // `@NAME` is one of `lab.toml`.
        let folders = claude.plugins.iter_mut().flatten();
        folders.filter(|folder| !folder.to_string_lossy().starts_with('@')).for_each(whole);
        claude.session.iter_mut().flat_map(|session| &mut session.before).for_each(whole);
        // A name without folders is looked for in the PATH.
        claude.program.iter_mut().filter(|program| program.components().count() > 1).for_each(whole);
        claude
    }

    /// The plugins that an arm says, read now. The error says which one nobody can give to Claude Code, and why.
    pub fn plugins(&self, arm: usize) -> Result<Vec<Plugin>> {
        let said = self.claude(arm).plugins.unwrap_or_default();
        let name = &self.arms[arm].arm.name;
        plugins::of(&said, &self.plugins).with_context(|| format!("the plugins of the arm `{name}`"))
    }

    /// The scenario of our provider for a program that starts Claude Code by itself, with its whole path.
    pub fn scenario(&self) -> Option<PathBuf> {
        self.experiment.workload.simulate().map(|path| self.folder.join(path))
    }

    /// The time that a run has with this task.
    pub fn horizon_s(&self, task: Option<&Task>) -> f64 {
        // Whoever says for how long a session goes on has said it all.
        if let Workload::Long { for_s, .. } = self.experiment.workload {
            return for_s;
        }
        self.timeout_s.or(task.map(|task| task.timeout_s)).unwrap_or(self.experiment.schedule.timeout_s)
    }

    /// Whether the real provider answers, or ours. Not some arms each.
    pub fn dataset(&self) -> Result<Dataset> {
        if self.scenario().is_some() {
            return Ok(Dataset::Simulated);
        }
        let simulated = (0..self.arms.len()).filter(|arm| self.claude(*arm).simulate.is_some()).count();
        match simulated {
            0 => Ok(Dataset::Real),
            all if all == self.arms.len() => Ok(Dataset::Simulated),
            _ => {
                bail!("{}: some arms are simulated and others are not, and nobody can compare that", self.experiment.id)
            }
        }
    }

    fn files_are_there(&self, problems: &mut Vec<String>) {
        if let Some(file) = self.scenario().filter(|file| !file.is_file()) {
            problems.push(format!("the scenario {} is not there", file.display()));
        }
        for rule in &self.experiment.rules {
            let ours = rule.command.iter().filter_map(|word| word.strip_prefix("{experiment}/"));
            for file in ours.map(|name| self.folder.join(name)).filter(|file| !file.exists()) {
                problems.push(format!("the rule `{}` needs {}, which is not there", rule.name, file.display()));
            }
        }
        for (at, one) in self.arms.iter().enumerate() {
            let claude = self.claude(at);
            for (name, file) in &claude.files {
                if !crate::copy::stays(name) {
                    problems.push(format!("the arm `{}` puts `{name}` outside of the copy", one.arm.name));
                }
                if !file.is_file() {
                    problems.push(format!("the arm `{}` needs {}, which is not there", one.arm.name, file.display()));
                }
            }
            let before = claude.session.iter().flat_map(|session| &session.before);
            for file in claude.mcp_config.iter().chain(&claude.simulate).chain(before) {
                if !file.is_file() {
                    problems.push(format!("the arm `{}` needs {}, which is not there", one.arm.name, file.display()));
                }
            }
            let reads_user = claude.setting_sources.as_ref().is_none_or(|all| all.iter().any(|one| one == "user"));
            if claude.plugins.is_some() && claude.simulate.is_none() && reads_user {
                problems.push(format!(
                    "the arm `{}` has `plugins` and reads the settings of whoever measures, that can bring others: say \
                     `setting_sources` without `user`",
                    one.arm.name
                ));
            }
            let named = one.arm.env.keys();
            for name in named.filter(|name| ["CLAUDE_CODE_EFFORT_LEVEL", "ANTHROPIC_MODEL"].contains(&name.as_str())) {
                problems.push(format!("the arm `{}` sets {name}: the model and the effort have fields", one.arm.name));
            }
        }
    }
}
