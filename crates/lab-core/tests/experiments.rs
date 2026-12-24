//! The experiments and the suites that are in this repository can run as they are written, and say what they cost.

use lab_core::experiment::{Arm, Experiment, Level, Workload};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Each file of a folder, in order, with its text and what it says.
fn all(folder: &str) -> Vec<(PathBuf, String, Experiment)> {
    let mut paths: Vec<_> = std::fs::read_dir(root().join(folder))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ending| ending == "toml"))
        .collect();
    paths.sort();
    let read = |path: PathBuf| {
        let text = std::fs::read_to_string(&path).unwrap();
        let experiment = toml::from_str(&text).unwrap_or_else(|problem| panic!("{}: {problem}", path.display()));
        (path, text, experiment)
    };
    paths.into_iter().map(read).collect()
}

fn everything() -> Vec<(PathBuf, String, Experiment)> {
    let mut found = all("experiments");
    found.extend(all("suites"));
    found
}

/// The arms, or the levels of the factors that make them.
fn arms(experiment: &Experiment) -> impl Iterator<Item = &Arm> {
    experiment.arms.iter().chain(experiment.factors.iter().flat_map(|factor| &factor.levels))
}

#[test]
fn every_one_can_run_as_it_is_written() {
    let found = everything();
    assert!(found.len() > 40, "only {}", found.len());
    for (path, _, experiment) in &found {
        assert_eq!(experiment.problems(), Vec::<String>::new(), "{}", path.display());
    }
}

#[test]
fn a_file_is_called_as_what_it_has_inside_and_no_number_is_missing() {
    for (number, (path, _, experiment)) in (1..).zip(all("experiments")) {
        assert_eq!(path.file_stem().unwrap().to_str().unwrap(), experiment.id.as_str());
        assert_eq!(experiment.id.as_str(), format!("EXP-{number:04}"));
    }
    let suites = all("suites");
    assert_eq!(suites.len(), 12);
    for (number, (path, _, suite)) in (1..).zip(suites) {
        assert_eq!(path.file_stem().unwrap().to_str().unwrap(), format!("B{number:02}"));
        assert_eq!(suite.id.as_str(), format!("EXP-B{number:02}"));
    }
}

#[test]
fn the_backlog_goes_by_impact_and_its_table_says_the_same() {
    let table = std::fs::read_to_string(root().join("experiments/README.md")).unwrap();
    let mut before = Level::High;
    for (_, _, experiment) in all("experiments") {
        assert!(experiment.impact <= before, "{} is after one that matters less", experiment.id);
        before = experiment.impact;
        let id = &experiment.id;
        let impact = format!("{:?}", experiment.impact).to_lowercase();
        let row = table.lines().find(|line| line.starts_with(&format!("| [{id}]({id}.toml) |")));
        let row = row.unwrap_or_else(|| panic!("{id} is not in the table"));
        assert!(row.contains(&format!("| {} |", experiment.title)), "{row}");
        assert!(row.contains(&format!("| {impact} | `{}` |", experiment.metrics.primary)), "{row}");
    }
}

#[test]
fn the_first_lines_say_how_many_runs_it_is_and_what_is_synthetic() {
    for (path, text, experiment) in everything() {
        let runs = match &experiment.workload {
            Workload::Claude { tasks, copies, .. } => tasks.len() * copies.iter().sum::<u32>() as usize,
            Workload::Load { copies, .. } => copies.iter().sum::<u32>() as usize,
            Workload::Command { .. } | Workload::Probe { .. } => 1,
        };
        let arms = if experiment.factors.is_empty() {
            experiment.arms.len()
        } else {
            experiment.factors.iter().map(|factor| factor.levels.len()).product()
        };
        let schedule = &experiment.schedule;
        let runs = runs * arms * schedule.blocks as usize * schedule.cache.len();
        assert!(text.starts_with(&format!("# Cost: {runs} ")), "{} has {runs} runs", path.display());
        assert!(text.lines().any(|line| line.starts_with("# Synthetic: ")), "{}", path.display());
    }
}

#[test]
fn whole_tasks_have_the_same_model_and_effort_and_count_what_is_on_the_list() {
    let list = std::fs::read_to_string(root().join("docs/metrics.md")).unwrap();
    let tasks: BTreeSet<_> = (1..=10).map(|number| format!("EP-{number:02}")).collect();
    for (path, _, experiment) in everything() {
        let Workload::Claude { tasks: wanted, claude, .. } = &experiment.workload else { continue };
        let name = path.display();
        assert_eq!(claude.model.as_deref(), Some("claude-opus-5-6"), "{name}");
        assert_eq!(claude.effort.as_deref(), Some("medium"), "{name}");
        assert!(arms(&experiment).all(|arm| arm.claude.model.is_none() && arm.claude.effort.is_none()), "{name}");
        for task in wanted {
            assert!(tasks.contains(task.as_str()), "{name}: {task}");
        }
        for metric in experiment.metrics.secondary.iter().chain([&experiment.metrics.primary]) {
            assert!(list.contains(&format!("`{metric}`")), "{name}: {metric} is not in docs/metrics.md");
        }
    }
}

#[test]
fn the_files_that_an_arm_needs_are_there() {
    let mut used = BTreeSet::new();
    for (path, _, experiment) in everything() {
        for file in arms(&experiment).flat_map(|arm| arm.claude.files.values()) {
            let file = path.parent().unwrap().join(file);
            assert!(file.is_file(), "{} wants {}", path.display(), file.display());
            used.insert(file.file_name().unwrap().to_owned());
        }
    }
    for entry in std::fs::read_dir(root().join("experiments/files")).unwrap() {
        let name = entry.unwrap().file_name();
        assert!(used.contains(&name), "nobody uses experiments/files/{}", name.display());
    }
}
