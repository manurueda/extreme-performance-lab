//! How the programme goes: its phases, what each one needs to be finished, and what is missing, from what there is.

use crate::adopt::in_place;
use crate::ledger::{Life, Stand, Step};
use crate::register::{Register, tasks};
use crate::siblings;
use crate::stale::{Age, Aged};
use anyhow::Result;
use lab_core::experiment::{Experiment, Line, Workload};
use lab_core::folder::{Folder, Kind};
use lab_core::lab::Lab;
use lab_core::run::{Dataset, RunRecord};
use lab_core::task::{Split, Task};
use lab_core::{ExperimentId, TaskId};
use lab_stats::Answer;
use lab_store::{Store, Which};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// How something that a phase needs is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Is {
    /// It is there.
    Done,
    /// It is not.
    Missing,
    /// Nobody can tell from here.
    Unknown,
}

/// Something that a phase needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Need {
    /// What it is.
    pub what: String,
    /// How it is.
    pub is: Is,
    /// How we know, or what to do about it.
    pub why: String,
}

/// A phase of the programme.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Phase {
    /// From 0 to 4.
    pub number: u8,
    /// Its name.
    pub name: &'static str,
    /// Whether nothing is missing.
    pub finished: bool,
    /// What it needs.
    pub needs: Vec<Need>,
}

/// Everything that is known about a lab.
#[derive(Debug, Default)]
pub struct Known {
    /// The experiments.
    pub register: Register,
    /// What happened to each, also to those whose file is not there any more.
    pub lives: BTreeMap<ExperimentId, Life>,
}

impl Known {
    /// Reads the experiments and what happened to them.
    pub fn read(lab: &Lab) -> Result<Self> {
        let register = Register::read(lab)?;
        let mut ids: BTreeSet<_> = register.all.keys().cloned().collect();
        if let Ok(entries) = std::fs::read_dir(lab.decisions()) {
            let names = entries.flatten().map(|entry| entry.file_name().to_string_lossy().into_owned());
            ids.extend(names.filter(|name| crate::register::good_id(name)).map(ExperimentId::from));
        }
        let lives = ids.into_iter().map(|id| Life::read(lab, &id).map(|life| (id, life))).collect::<Result<_>>()?;
        Ok(Self { register, lives })
    }

    /// The experiments that have both a file and something that happened.
    fn both(&self) -> impl Iterator<Item = (&Experiment, &Life)> {
        self.lives.iter().filter_map(|(id, life)| Some((&self.register.all.get(id)?.experiment, life)))
    }
}

fn need(what: impl Into<String>, done: bool, yes: impl Into<String>, no: impl Into<String>) -> Need {
    let (is, why) = if done { (Is::Done, yes.into()) } else { (Is::Missing, no.into()) };
    Need { what: what.into(), is, why }
}

/// Works out how each phase is. `aged` is what `stale` says, or why it cannot say it.
pub fn status(lab: &Lab, known: &Known, aged: Result<Vec<Aged>, String>) -> Result<Vec<Phase>> {
    let (tasks, _) = tasks(lab);
    let (mut runs, mut overhead) = (Vec::new(), Vec::new());
    if lab.runs().is_dir() {
        let mut store = Store::open(lab)?;
        store.import_all()?;
        runs = store.runs(&Which::of(Dataset::Real))?;
        overhead = store.measures(&Which::of(Dataset::Real), Some("profiler.overhead"))?;
    }
    // Without the arm that has nothing on, there is nothing to compare with.
    let has = |nothing: bool| {
        overhead.iter().any(|row| {
            let is_nothing = row.measure.labels.get("sources").is_some_and(|sources| sources == "none");
            is_nothing == nothing && row.measure.metrics.values().any(|series| !series.samples.is_empty())
        })
    };
    let probed = has(true) && has(false);
    let phases = [
        ("Instrument", instrument(lab, known, &tasks, &runs, probed)),
        ("Investigate in parallel", investigate(known)),
        ("Build prototypes", prototypes(known, &runs)),
        ("Put together", put_together(lab, known, &tasks)),
        ("Go on", go_on(known, aged)),
    ];
    let phase = |(number, (name, needs)): (usize, (&'static str, Vec<Need>))| Phase {
        number: number as u8,
        name,
        finished: needs.iter().all(|need| need.is == Is::Done),
        needs,
    };
    Ok(phases.into_iter().enumerate().map(phase).collect())
}

/// Whether it was compared with real numbers, and what came out.
fn answer(life: &Life) -> Option<Answer> {
    let entry = life.last_of(|step| matches!(step, Step::Measured(_)))?;
    let Step::Measured(found) = &entry.step else { return None };
    (found.evidence.dataset == Dataset::Real).then(|| found.main().map(|main| main.answer)).flatten()
}

fn list<'a>(ids: impl IntoIterator<Item = &'a Experiment>) -> String {
    ids.into_iter().map(|one| one.id.as_str()).collect::<Vec<_>>().join(", ")
}

fn instrument(
    lab: &Lab,
    known: &Known,
    tasks: &BTreeMap<lab_core::TaskId, Task>,
    runs: &[RunRecord],
    probed: bool,
) -> Vec<Need> {
    let inventories = inventories(lab);
    let machine =
        inventories.machine || runs.iter().any(|run| run.environment.cpu.is_some() && run.environment.os.is_some());
    let reserved = tasks.values().filter(|task| task.split == Split::Reserved).count();
    let hidden = tasks.values().filter(|task| task.checks.iter().any(|check| check.hidden.is_some())).count();
    let checked = runs.iter().filter(|run| run.task.is_some() && run.validation_ms.is_some()).count();
    let of_claude = |one: &Experiment| matches!(one.workload, Workload::Claude { .. });
    let baselines: Vec<_> = known
        .both()
        .filter(|(one, life)| {
            let real = |entry: &crate::ledger::Entry| {
                matches!(&entry.step, Step::Baseline { evidence } if evidence.dataset == Dataset::Real)
            };
            of_claude(one) && life.entries.iter().any(real)
        })
        .map(|(one, _)| one)
        .collect();
    let overhead: Vec<_> = known
        .both()
        .filter(|(one, life)| one.line == Line::Observability && names_profiler(one) && answer(life).is_some())
        .map(|(one, _)| one)
        .collect();
    let bench = siblings::find("cc-bench").is_some();
    vec![
        need(
            "an inventory of Claude Code",
            inventories.claude,
            "in private/",
            "`cc-lab audit` makes one, and it goes in private/ as JSON",
        ),
        need(
            "an inventory of the machine",
            machine,
            "its processor and its system are known",
            "`cc-lab host --json environment > private/machine.json`",
        ),
        need(
            "a harness that works",
            bench && !runs.is_empty(),
            format!("{} real runs", runs.len()),
            if bench { "cc-bench is here, and there is no real run yet" } else { "cc-bench is not here" },
        ),
        need(
            "tasks to develop with, and reserved ones",
            reserved > 0 && reserved < tasks.len(),
            format!("{} tasks, {reserved} of them reserved", tasks.len()),
            format!("there are {} tasks, and {reserved} of them are reserved. Both halves are needed", tasks.len()),
        ),
        need(
            "independent validation",
            hidden > 0 && checked > 0,
            format!("{hidden} tasks have hidden checks, and {checked} real runs went through theirs"),
            format!("{hidden} tasks have hidden checks, and {checked} real runs went through theirs"),
        ),
        need(
            "a baseline of whole tasks",
            !baselines.is_empty(),
            list(baselines.iter().copied()),
            "no experiment of kind `claude` has one with real numbers: `cc-lab baseline EXP`",
        ),
        need(
            "what the profiler itself costs",
            probed || !overhead.is_empty(),
            if overhead.is_empty() { "a run of its probe says it".to_owned() } else { list(overhead.iter().copied()) },
            "no real run has what `cc-profiler probe overhead` prints, and no experiment of the line `observability` \
             compares with and without cc-profiler",
        ),
    ]
}

fn names_profiler(one: &Experiment) -> bool {
    let text = serde_json::to_string(&(&one.workload, &one.arms, &one.factors)).unwrap_or_default();
    text.contains("profiler")
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Inventories {
    claude: bool,
    machine: bool,
}

/// Looks for inventories in `private/`, by what they say and not by their name.
fn inventories(lab: &Lab) -> Inventories {
    fn look(folder: &Folder, deeper: u8, found: &mut Inventories) {
        for (name, kind) in folder.entries().unwrap_or_default() {
            match kind {
                // Those two are ours, and are changes of configurations.
                Kind::Folder if deeper > 0 && name != "adopted" && name != "changes" => {
                    if let Ok(inside) = folder.enter(&name) {
                        look(&inside, deeper - 1, found);
                    }
                }
                Kind::File if name.to_string_lossy().ends_with(".json") => {
                    let content = folder.read(&name).ok().and_then(|file| {
                        use std::io::Read;
                        let mut bytes = Vec::new();
                        file.take(32 << 20).read_to_end(&mut bytes).ok()?;
                        serde_json::from_slice::<serde_json::Value>(&bytes).ok()
                    });
                    let has = |names: &[&str]| {
                        content.as_ref().is_some_and(|value| names.iter().all(|name| !value[*name].is_null()))
                    };
                    found.claude |= has(&["installations", "settings", "made"]);
                    found.machine |= has(&["os", "cpu"]);
                }
                _ => {}
            }
        }
    }
    let mut found = Inventories::default();
    if let Ok(folder) = Folder::open(lab.root()).and_then(|root| root.enter("private")) {
        look(&folder, 3, &mut found);
    }
    found
}

fn investigate(known: &Known) -> Vec<Need> {
    let lines = [
        Line::Hardware,
        Line::Terminal,
        Line::Runtime,
        Line::Network,
        Line::Tokens,
        Line::Mcp,
        Line::Filesystem,
        Line::Build,
        Line::Distributed,
        Line::Observability,
        Line::Prompts,
        Line::Configuration,
        Line::Tools,
    ];
    let of_line = |line: Line| {
        let written: Vec<_> = known.register.all.values().filter(|one| one.experiment.line == line).collect();
        let measured: Vec<_> =
            known.both().filter(|(one, life)| one.line == line && answer(life).is_some()).map(|(one, _)| one).collect();
        let no = match written.len() {
            0 => "nobody has asked anything yet".to_owned(),
            1 => format!("{} is written, and has no answer with real numbers", written[0].experiment.id),
            some => format!("{some} experiments are written, and none has an answer with real numbers"),
        };
        need(format!("an answer about {}", word(line)), !measured.is_empty(), list(measured.iter().copied()), no)
    };
    lines.into_iter().map(of_line).collect()
}

/// The name of a line, as it is written in an experiment.
pub fn word(line: Line) -> String {
    serde_json::to_value(line).ok().and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_default()
}

fn prototypes(known: &Known, runs: &[RunRecord]) -> Vec<Need> {
    let phases = |run: &&RunRecord| {
        run.task.is_some()
            && run.valid()
            && run.metrics.iter().any(|(name, value)| name.starts_with("phase_") && value.value().is_some())
    };
    let seen = runs.iter().filter(phases).count();
    let good: Vec<_> =
        known.both().filter(|(_, life)| answer(life) == Some(Answer::Adopt)).map(|(one, _)| one).collect();
    let again: Vec<_> = known.both().filter(|(_, life)| reproduced(life)).map(|(one, _)| one).collect();
    vec![
        need(
            "where the time of a task goes",
            seen > 0,
            format!("{seen} real runs say it by phases"),
            "no real run of a task says its phases, so nobody knows what is worth building",
        ),
        need(
            "something that is better",
            !good.is_empty(),
            list(good.iter().copied()),
            "no comparison with real numbers says `adopt` yet",
        ),
        need(
            "somebody else who gets the same",
            !again.is_empty(),
            list(again.iter().copied()),
            "nothing good has been reproduced: `cc-lab reproduced EXP --by NAME`",
        ),
    ]
}

fn reproduced(life: &Life) -> bool {
    life.entries.iter().any(|entry| {
        matches!(&entry.step, Step::Reproduced(found)
            if found.evidence.dataset == Dataset::Real && found.main().is_some_and(|main| main.answer == Answer::Adopt))
    })
}

fn put_together(lab: &Lab, known: &Known, tasks: &BTreeMap<TaskId, Task>) -> Vec<Need> {
    let which = |good: &dyn Fn(&Experiment, &Life) -> bool| -> Vec<&Experiment> {
        known.both().filter(|(one, life)| good(one, life)).map(|(one, _)| one).collect()
    };
    let together = which(&|one, life| one.factors.len() > 1 && answer(life).is_some());
    let reserved = which(&|_, life| {
        life.entries.iter().any(|entry| match &entry.step {
            Step::Measured(found) | Step::Reproduced(found) => {
                found.evidence.dataset == Dataset::Real
                    && found.reserved().is_some_and(|found| found.answer != Answer::Reject)
            }
            _ => false,
        })
    });
    // The experiment can name them, and so can its tasks.
    let has_critical = |one: &Experiment| {
        let of_task = |id: &TaskId| tasks.get(id).is_some_and(|task| task.checks.iter().any(|check| check.critical));
        !one.decision.critical_checks.is_empty()
            || matches!(&one.workload, Workload::Claude { tasks, .. } if tasks.iter().any(of_task))
    };
    let safe = which(&|one, life| has_critical(one) && answer(life).is_some_and(|answer| answer != Answer::Reject));
    let approved = which(&|_, life| matches!(life.stand(), Stand::Approved | Stand::Adopted));
    let adopted = which(&|_, life| life.stand() == Stand::Adopted);
    let without: Vec<_> = adopted.iter().filter(|one| !in_place(lab, &one.id).unwrap_or(false)).copied().collect();
    let can_go_back = match (adopted.is_empty(), without.is_empty()) {
        (true, _) => need("something in place that can go back", false, "", "nothing is adopted"),
        (false, true) => need("something in place that can go back", true, list(adopted), ""),
        (false, false) => Need {
            what: "something in place that can go back".into(),
            is: Is::Unknown,
            why: format!("what there was before {} is not on this computer", list(without)),
        },
    };
    vec![
        need(
            "the good ones measured together",
            !together.is_empty(),
            list(together.iter().copied()),
            "no experiment with several factors has an answer, and improvements do not add up by themselves",
        ),
        need(
            "a run over the reserved tasks",
            !reserved.is_empty(),
            list(reserved.iter().copied()),
            "nothing has run over them, or they said no: `cc-bench run EXP --reserved`",
        ),
        need(
            "checks of security and integrity",
            !safe.is_empty(),
            list(safe.iter().copied()),
            "no measured experiment has a critical check, of its own or of its tasks",
        ),
        need(
            "the approval of a person",
            !approved.is_empty(),
            list(approved.iter().copied()),
            "nobody has approved anything: `cc-lab approve EXP`",
        ),
        can_go_back,
    ]
}

fn go_on(known: &Known, aged: Result<Vec<Aged>, String>) -> Vec<Need> {
    let fresh = match aged {
        Err(why) => Need { what: "baselines of today".into(), is: Is::Unknown, why },
        Ok(all) if all.is_empty() => need("baselines of today", false, "", "there is no baseline"),
        Ok(all) => {
            let old: Vec<_> =
                all.iter().filter(|one| one.age == Age::Stale).map(|one| one.experiment.as_str()).collect();
            let unknown = all.iter().filter(|one| one.age == Age::Unknown).count();
            if old.is_empty() && unknown > 0 {
                let why = format!("of {unknown} nobody can tell from here: `cc-lab stale`");
                Need { what: "baselines of today".into(), is: Is::Unknown, why }
            } else {
                need(
                    "baselines of today",
                    old.is_empty(),
                    "nothing has changed since",
                    format!("to repeat: {}", old.join(", ")),
                )
            }
        }
    };
    let again: Vec<_> = known
        .lives
        .iter()
        .filter(|(_, life)| life.entries.iter().filter(|entry| matches!(entry.step, Step::Baseline { .. })).count() > 1)
        .map(|(id, _)| id.as_str())
        .collect();
    let broken: Vec<_> =
        known.lives.iter().filter(|(_, life)| !life.problems.is_empty()).map(|(id, _)| id.as_str()).collect();
    let decided = known.lives.values().filter(|life| !life.entries.is_empty()).count();
    let negative = known.lives.values().filter(|life| life.stand() == Stand::Rejected).count();
    let history = if broken.is_empty() {
        need(
            "a history that can be trusted",
            decided > 0,
            format!("{decided} experiments, and {negative} of them were rejected and are kept"),
            "nothing has been decided yet",
        )
    } else {
        need("a history that can be trusted", false, "", format!("broken: {}", broken.join(", ")))
    };
    vec![
        fresh,
        need(
            "a baseline that was repeated",
            !again.is_empty(),
            again.join(", "),
            "none was, and Claude Code, the system, the model and the tools all change",
        ),
        history,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::tests::{parts, whole};

    #[test]
    fn an_empty_lab_has_everything_to_do() {
        let place = tempfile::tempdir().unwrap();
        let lab = Lab::open(place.path()).unwrap();
        let phases = status(&lab, &Known::read(&lab).unwrap(), Ok(Vec::new())).unwrap();
        assert_eq!(phases.iter().map(|phase| phase.number).collect::<Vec<_>>(), [0, 1, 2, 3, 4]);
        assert!(phases.iter().all(|phase| phase.needs.iter().all(|need| need.is == Is::Missing)), "{phases:#?}");
        assert_eq!(std::fs::read_dir(place.path()).unwrap().count(), 0);
    }

    #[test]
    fn the_probe_of_the_profiler_says_what_it_costs() {
        use lab_core::jsonl::Writer;
        use lab_core::measure::{Measure, Unit};
        use lab_core::run::example;
        let place = tempfile::tempdir().unwrap();
        let lab = Lab::open(place.path()).unwrap();
        for (sources, is) in [("none", Is::Missing), ("all", Is::Done)] {
            let run = RunRecord { dataset: Dataset::Real, ..example("A", 1.0) };
            let folder = lab.run(&run.run_id);
            let mut measure = Measure::new("profiler.overhead").label("sources", sources);
            measure.sample("wall_ms", Unit::Ms, 1.0);
            Writer::open(folder.join("measures.jsonl")).unwrap().write(&measure).unwrap();
            run.write(&folder).unwrap();
            let phases = status(&lab, &Known::default(), Ok(Vec::new())).unwrap();
            let found = phases[0].needs.iter().find(|need| need.what.contains("profiler")).unwrap();
            assert_eq!(found.is, is, "{sources}: {found:?}");
        }
    }

    #[test]
    fn it_goes_by_what_there_is() {
        let place = tempfile::tempdir().unwrap();
        let lab = Lab::open(place.path()).unwrap();
        let write = |path: &str, text: &str| {
            let path = place.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("private/deep/a.json", r#"{"installations": [], "settings": [], "made": "x"}"#);
        write("private/changes/b.json", r#"{"os": "x", "cpu": "y"}"#);
        write("private/c.json", "{");
        write(
            "experiments/EXP-0001.toml",
            r#"
            id = "EXP-0001"
            title = "t"
            line = "observability"
            hypothesis = "h"
            impact = "low"
            owner = "ada"
            rollback = "r"
            workload = { kind = "command", command = ["{how}"] }
            metrics = { primary = "wall_ms" }
            arm = [{ name = "A", role = "baseline", vars = { how = "true" } }, { name = "C", vars = { how = "cc-profiler" } }]
            "#,
        );
        let mut life = Life::default();
        for (step, by) in whole() {
            life.add(&lab, &"EXP-0001".into(), &parts(), step, by, "").unwrap();
        }
        let phases = status(&lab, &Known::read(&lab).unwrap(), Err("cc-host is not here".into())).unwrap();
        let is = |phase: usize, what: &str| {
            phases[phase].needs.iter().find(|need| need.what.contains(what)).unwrap_or_else(|| panic!("{what}")).is
        };
        assert_eq!(is(0, "inventory of Claude"), Is::Done);
        assert_eq!(is(0, "inventory of the machine"), Is::Missing);
        assert_eq!(is(0, "profiler"), Is::Done);
        assert_eq!(is(0, "baseline"), Is::Missing, "it is of a program, and not of a task");
        assert_eq!(is(1, "observability"), Is::Done);
        assert_eq!(is(1, "prompts"), Is::Missing);
        assert_eq!(is(2, "better"), Is::Done);
        assert_eq!(is(2, "somebody else"), Is::Done);
        assert_eq!(is(3, "approval"), Is::Done);
        assert_eq!(is(3, "go back"), Is::Missing);
        assert_eq!(is(4, "today"), Is::Unknown);
        assert_eq!(is(4, "history"), Is::Done);
    }
}
