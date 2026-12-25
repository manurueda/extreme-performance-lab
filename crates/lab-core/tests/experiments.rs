//! The experiments and the suites that are in this repository can run as they are written, and say what they cost.

use lab_core::experiment::{Arm, Experiment, Level, Role, Workload};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The files of a folder that are TOML, in order, with their text.
fn files(folder: &str) -> Vec<(PathBuf, String)> {
    let mut paths: Vec<_> = std::fs::read_dir(root().join(folder))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ending| ending == "toml"))
        .collect();
    paths.sort();
    paths.into_iter().map(|path| (path.clone(), std::fs::read_to_string(path).unwrap())).collect()
}

fn name(path: &Path) -> &str {
    path.file_stem().unwrap().to_str().unwrap()
}

/// Each experiment, with its file and its text. First the backlog, and then those of the suites.
fn everything() -> Vec<(PathBuf, String, Experiment)> {
    let read = |(path, text): (PathBuf, String)| {
        let experiment = toml::from_str(&text).unwrap_or_else(|problem| panic!("{}: {problem}", path.display()));
        (path, text, experiment)
    };
    files("experiments").into_iter().map(read).collect()
}

fn backlog() -> Vec<(PathBuf, String, Experiment)> {
    everything().into_iter().filter(|(path, ..)| name(path).starts_with("EXP-0")).collect()
}

/// The arms, or the levels of the factors that make them.
fn arms(experiment: &Experiment) -> impl Iterator<Item = &Arm> {
    experiment.arms.iter().chain(experiment.factors.iter().flat_map(|factor| &factor.levels))
}

/// The tasks that anybody has with this repository, ours and the examples of a real one, and in which half each one is.
fn tasks() -> BTreeMap<String, String> {
    let folders = ["fixtures", "fixtures/examples"].map(|folder| std::fs::read_dir(root().join(folder)).unwrap());
    let texts = folders.into_iter().flatten().filter_map(|entry| {
        let task = std::fs::read_to_string(entry.unwrap().path().join("task.toml")).ok()?;
        let task: toml::Table = task.parse().unwrap();
        let said = |name: &str| task[name].as_str().unwrap().to_owned();
        Some((said("id"), said("split")))
    });
    texts.collect()
}

/// The files of ours that a command starts.
fn started(experiment: &Experiment) -> Vec<PathBuf> {
    let (Workload::Command { command, .. } | Workload::Probe { command, .. } | Workload::Load { command, .. }) =
        &experiment.workload
    else {
        return Vec::new();
    };
    command.iter().filter_map(|word| word.strip_prefix("experiments/")).map(PathBuf::from).collect()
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
    for (path, _, experiment) in everything() {
        assert_eq!(name(&path), experiment.id.as_str());
    }
    for (number, (path, ..)) in (1..).zip(backlog()) {
        assert_eq!(name(&path), format!("EXP-{number:04}"));
    }
}

#[test]
fn the_suites_are_twelve_and_name_experiments_that_are_there() {
    let ids: BTreeSet<_> = everything().iter().map(|(_, _, experiment)| experiment.id.to_string()).collect();
    let mut named = BTreeSet::new();
    let suites = files("suites");
    assert_eq!(suites.len(), 12);
    for (number, (path, text)) in (1..).zip(suites) {
        let suite: toml::Table = toml::from_str(&text).unwrap();
        assert_eq!(name(&path), format!("B{number:02}"));
        assert_eq!(suite["id"].as_str(), Some(name(&path)));
        assert!(suite["title"].as_str().is_some_and(|title| !title.is_empty()));
        let wanted = suite["experiments"].as_array().unwrap();
        assert!(!wanted.is_empty());
        for id in wanted.iter().map(|id| id.as_str().unwrap()) {
            assert!(ids.contains(id), "{} wants {id}", path.display());
            named.insert(id.to_owned());
        }
    }
    let forgotten: Vec<_> = ids.iter().filter(|id| id.starts_with("EXP-B") && !named.contains(*id)).collect();
    assert!(forgotten.is_empty(), "no suite has {forgotten:?}");
}

#[test]
fn the_table_goes_by_impact_and_says_the_same_as_the_files() {
    let table = std::fs::read_to_string(root().join("experiments/README.md")).unwrap();
    let rows: Vec<&str> = table.lines().filter(|line| line.starts_with("| [EXP-")).collect();
    let mut before = Level::High;
    let mut named = BTreeSet::new();
    for row in &rows {
        let id = row["| [".len()..].split(']').next().unwrap();
        let (_, _, experiment) = backlog().into_iter().find(|(path, ..)| name(path) == id).expect(id);
        assert!(named.insert(id.to_owned()), "{id} is there twice");
        assert!(row.starts_with(&format!("| [{id}]({id}.toml) | {} |", experiment.title)), "{row}");
        let impact = format!("{:?}", experiment.impact).to_lowercase();
        assert!(row.contains(&format!("| {impact} | `{}` |", experiment.metrics.primary)), "{row}");
        assert!(experiment.impact <= before, "{id} is after one that matters less");
        before = experiment.impact;
    }
    assert_eq!(rows.len(), backlog().len(), "some experiment is not in the table");
}

#[test]
fn the_first_lines_say_how_many_runs_it_is_and_what_is_synthetic() {
    let halves = tasks();
    for (path, text, experiment) in everything() {
        let runs = match &experiment.workload {
            Workload::Claude { tasks, copies, .. } => tasks.len() * copies.iter().sum::<u32>() as usize,
            Workload::Load { copies, .. } => copies.iter().sum::<u32>() as usize,
            // A long session has one run, however many pieces there are in it.
            Workload::Command { .. } | Workload::Probe { .. } | Workload::Long { .. } => 1,
        };
        let arms = if experiment.factors.is_empty() {
            experiment.arms.iter().filter(|arm| !arm.if_asked).count()
        } else {
            let run = |levels: &[Arm]| levels.iter().filter(|level| !level.if_asked).count();
            experiment.factors.iter().map(|factor| run(&factor.levels)).product()
        };
        let schedule = &experiment.schedule;
        let runs = runs * arms * schedule.blocks as usize * schedule.cache.len();
        assert!(text.starts_with(&format!("# Cost: {runs} ")), "{} has {runs} runs", path.display());
        assert!(text.lines().any(|line| line.starts_with("# Synthetic: ")), "{}", path.display());

        // Whoever begins knows how many of them wait for the end, and there is something to begin with.
        let named = experiment.workload.tasks();
        let reserved = named.iter().filter(|task| halves[task.as_str()] == "reserved").count();
        assert!(reserved == 0 || reserved < named.len(), "{} has only reserved tasks", path.display());
        let first: String = text.lines().take(3).collect::<Vec<_>>().join(" ");
        let waiting = format!(" {} of them are of reserved tasks", runs * reserved / named.len().max(1));
        assert_eq!(first.contains(&waiting), reserved > 0, "{}: {waiting}", path.display());
    }
}

#[test]
fn whole_tasks_have_the_same_model_and_effort_and_count_what_is_on_the_list() {
    let list = std::fs::read_to_string(root().join("docs/metrics.md")).unwrap();
    let tasks = tasks();
    for (path, _, experiment) in everything() {
        let Some(claude) = experiment.workload.claude() else { continue };
        let wanted = experiment.workload.tasks();
        let name = name(&path);
        assert_eq!(claude.model.as_deref(), Some("claude-opus-5-6"), "{name}");
        assert_eq!(claude.effort.as_deref(), Some("medium"), "{name}");
        assert!(arms(&experiment).all(|arm| arm.claude.model.is_none() && arm.claude.effort.is_none()), "{name}");
        for task in wanted {
            assert!(tasks.contains_key(task.as_str()), "{name}: {task}");
        }
        for metric in experiment.metrics.secondary.iter().chain([&experiment.metrics.primary]) {
            assert!(list.contains(&format!("`{metric}`")), "{name}: {metric} is not in docs/metrics.md");
        }
    }
}

#[test]
fn whole_tasks_can_be_put_against_what_somebody_has_today() {
    for (path, _, experiment) in everything() {
        // The arms of a factorial are combinations, and that is not one of them.
        if experiment.workload.claude().is_none() || !experiment.factors.is_empty() {
            continue;
        }
        let mut today = experiment.arms.iter().filter(|arm| arm.role == Role::Current);
        assert!(today.any(|arm| arm.name == "as it is today"), "{}", path.display());
    }
}

/// Nothing is approved without the reserved tasks. An experiment that proposes nothing says so in how to go back.
#[test]
fn whole_tasks_with_something_to_adopt_have_a_reserved_one() {
    let halves = tasks();
    for (path, _, experiment) in everything() {
        let Workload::Claude { tasks, .. } = &experiment.workload else { continue };
        if experiment.rollback.starts_with("Nothing to undo: it only ") {
            continue;
        }
        let proposes = arms(&experiment).any(|arm| arm.role == Role::Candidate);
        assert!(proposes, "{} proposes nothing, and its rollback does not say that it only measures", path.display());
        let reserved = tasks.iter().any(|task| halves[task.as_str()] == "reserved");
        assert!(reserved, "{} could never be adopted: it has no reserved task", path.display());
    }
}

#[test]
fn the_files_that_an_arm_needs_are_there() {
    let mut used = BTreeSet::new();
    for (path, _, experiment) in everything() {
        let said = |arm: &Arm| arm.claude.session.iter().flat_map(|session| session.before.clone()).collect::<Vec<_>>();
        let files = arms(&experiment)
            .flat_map(|arm| arm.claude.files.values().cloned().chain(arm.claude.mcp_config.clone()).chain(said(arm)));
        let words = experiment.rules.iter().flat_map(|rule| &rule.command);
        let of_rules = words.filter_map(|word| word.strip_prefix("{experiment}/")).map(PathBuf::from);
        for file in files.chain(started(&experiment)).chain(of_rules) {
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

/// The lab for what costs nothing. Its experiments never ask the real provider, whoever starts them.
#[test]
fn the_pieces_can_run_as_they_are_written_and_nobody_pays() {
    let all = files("pieces/experiments");
    let table = std::fs::read_to_string(root().join("pieces/README.md")).unwrap();
    let mut used = BTreeSet::new();
    for (number, (path, text)) in (1..).zip(&all) {
        let experiment: Experiment = toml::from_str(text).unwrap_or_else(|why| panic!("{}: {why}", path.display()));
        let id = format!("EXP-P{number:02}");
        assert_eq!((name(path), experiment.id.as_str()), (id.as_str(), id.as_str()));
        assert_eq!(experiment.problems(), Vec::<String>::new(), "{id}");
        assert!(table.contains(&format!("| [{id}](experiments/{id}.toml) | {} |", experiment.title)), "{id}");
        let copies = match &experiment.workload {
            Workload::Claude { copies, .. } | Workload::Load { copies, .. } => copies.iter().sum::<u32>(),
            _ => 1,
        };
        let arms = experiment.arms.iter().filter(|arm| !arm.if_asked).count();
        let runs = arms * (experiment.schedule.blocks * copies) as usize;
        assert!(text.starts_with(&format!("# Cost: {runs} ")), "{id} has {runs} runs");
        assert!(experiment.schedule.blocks >= 5, "{id}");
        let common = experiment.workload.claude();
        let of_arms = experiment.arms.iter().filter_map(|arm| arm.claude.simulate.as_ref());
        let of_all = common.and_then(|claude| claude.simulate.as_ref());
        let scenarios: Vec<_> = of_arms.chain(of_all).chain(experiment.workload.simulate()).collect();
        let is_free = |arm: &Arm| common.is_none_or(|common| common.with(&arm.claude).simulate.is_some());
        assert!(experiment.arms.iter().all(is_free), "{id} has an arm that asks the real provider");
        if common.is_none() && text.contains("claude -p") {
            assert!(experiment.workload.simulate().is_some(), "{id} starts Claude Code with the real provider");
        }
        for scenario in scenarios {
            assert!(path.parent().unwrap().join(scenario).is_file(), "{id} wants {}", scenario.display());
            used.insert(scenario.file_name().unwrap().to_owned());
        }
    }
    assert!(all.len() >= 16);
    for (path, _) in files("pieces/files") {
        let file = path.file_name().unwrap();
        // A probe gets its files in its command.
        let said = format!("\"files/{}\"", file.display());
        let in_a_command = all.iter().any(|(_, text)| text.contains(&said));
        assert!(used.contains(file) || in_a_command, "nobody uses {}", path.display());
    }
}
