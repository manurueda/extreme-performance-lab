//! What two arms of an experiment made, brought together for a review.
//!
//! `cc-bench` leaves in the folder of each run what Claude Code changed, as a patch. A review wants two folders with the
//! same names inside. This copies the patches there: for each task and block, the one of the baseline and the one of the
//! candidate.

use crate::done::{Of, RUNS};
use crate::files;
use anyhow::{Context, Result, ensure};
use lab_core::experiment::Experiment;
use lab_core::lab::Lab;
use lab_core::run::{Cache, Outcome, RunRecord};
use lab_core::{ExperimentId, RunId};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// No patch of a task is larger.
const LARGEST: u64 = 64 << 20;

/// What was copied.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Collected {
    /// Where the work of the baseline is.
    pub baseline: PathBuf,
    /// Where the work of the candidate is.
    pub candidate: PathBuf,
    /// The names that both have.
    pub pairs: Vec<String>,
    /// What only one of them has something for, and why the other one has not. A review of the others does not count it.
    pub left_out: BTreeMap<String, String>,
}

/// The files with what a run changed. Nothing if it has none, or they were put away.
fn patches(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).with_context(|| folder.display().to_string())? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type()?.is_file()
            && (name == "work.patch" || (name.starts_with("work-") && name.ends_with(".patch")))
        {
            found.push(entry.path());
        }
    }
    found.sort();
    Ok(found)
}

/// Whether a run delivered something that can be compared, and if not, why.
pub(crate) fn delivered(run: &RunRecord) -> Result<(), String> {
    if !run.problems.is_empty() {
        Err("it cannot be compared with the others".to_owned())
    } else if !matches!(run.outcome, Outcome::Accepted | Outcome::Rejected { .. }) {
        Err(format!("it delivered nothing: {}", run.outcome.word()))
    } else {
        Ok(())
    }
}

/// What a run is of, for both arms the same.
pub(crate) fn name(run: &RunRecord) -> Option<String> {
    let cold = if run.cache == Cache::Cold { "-cold" } else { "" };
    let copies = if run.copies > 1 { format!("-{}-at-once", run.copies) } else { String::new() };
    Some(format!("{}-{:03}{copies}{cold}", run.task.as_ref()?, run.repetition))
}

/// Copies what the two arms of an experiment made to `out`, a folder that is new or empty, and says there of which runs it
/// is.
pub fn collect(lab: &Lab, experiment: &ExperimentId, arms: [&str; 2], out: &Path) -> Result<Collected> {
    ensure!(arms[0] != arms[1], "an arm is not compared with itself");
    let mut work: [BTreeMap<String, Vec<PathBuf>>; 2] = Default::default();
    let mut without: [BTreeMap<String, String>; 2] = Default::default();
    let runs = lab.runs();
    let entries = std::fs::read_dir(&runs).with_context(|| format!("{} cannot be read", runs.display()))?;
    let mut seen = BTreeSet::new();
    // The criteria are those that were written before. Of an experiment whose file is not here, they are the usual ones.
    let file = lab.experiments().join(format!("{experiment}.toml"));
    let criteria =
        if file.is_file() { lab_core::read_toml::<Experiment>(&file)?.decision.criteria } else { Vec::new() };
    let mut found = Vec::new();
    for entry in entries {
        let folder = entry?.path();
        if !folder.join("run.json").is_file() {
            continue;
        }
        let run = RunRecord::read(&folder)?;
        if run.experiment.as_ref() == Some(experiment) {
            found.push((folder, run));
        }
    }
    found.sort_by(|(_, one), (_, other)| (one.started.utc, &one.run_id).cmp(&(other.started.utc, &other.run_id)));
    let mut ids: [BTreeMap<String, RunId>; 2] = Default::default();
    let mut without_patch = Vec::new();
    let mut tasks = BTreeMap::new();
    for (folder, run) in found {
        let (Some(side), Some(name)) = (arms.iter().position(|arm| *arm == run.arm), name(&run)) else {
            seen.insert(run.arm);
            continue;
        };
        let found = patches(&folder)?;
        let why = match delivered(&run) {
            Err(why) => why,
            Ok(()) if found.is_empty() => {
                without_patch.push(run.run_id);
                "there is no patch of it here".to_owned()
            }
            Ok(()) => {
                // Somebody may have run it again after a first try that failed.
                tasks.extend(run.task.map(|task| (name.clone(), task)));
                ids[side].insert(name.clone(), run.run_id);
                work[side].insert(name, found);
                continue;
            }
        };
        without[side].insert(name, why);
    }
    for (side, arm) in arms.iter().enumerate() {
        let others = seen.iter().map(|arm| format!("`{arm}`")).collect::<Vec<_>>().join(", ");
        let others = if others.is_empty() { String::new() } else { format!(". There are runs of {others}") };
        ensure!(!work[side].is_empty(), "no run of the arm `{arm}` of {experiment} has work to look at{others}");
    }

    let [mut baseline, mut candidate] = work;
    let mut left_out = BTreeMap::new();
    let all: BTreeSet<String> = baseline.keys().chain(candidate.keys()).cloned().collect();
    for name in all {
        for (side, mine) in [&baseline, &candidate].into_iter().enumerate() {
            if !mine.contains_key(&name) {
                let why = without[side].get(&name).map_or("nobody ran it", String::as_str);
                left_out.insert(name.clone(), format!("`{}`: {why}", arms[side]));
            }
        }
    }
    for name in left_out.keys() {
        baseline.remove(name);
        candidate.remove(name);
    }
    ensure!(!baseline.is_empty(), "nothing was delivered by both arms, so there is nothing to compare");

    files::fresh_folder(out)?;
    let places = ["baseline", "candidate"].map(|side| out.join(side));
    for (place, work) in places.iter().zip([&baseline, &candidate]) {
        for (name, found) in work {
            for path in found {
                let file = path.file_name().context("a patch without a name")?;
                files::write_new(&place.join(name).join(file), &files::read(path, LARGEST)?)?;
            }
        }
    }
    let [mut had, mut has] = ids;
    let both = |name: &String| Some((name.clone(), [had.remove(name)?, has.remove(name)?]));
    let of = Of {
        experiment: experiment.clone(),
        arms: arms.map(str::to_owned),
        without_patch,
        runs: baseline.keys().filter_map(both).collect(),
        tasks: tasks.into_iter().filter(|(name, _)| baseline.contains_key(name)).collect(),
        criteria,
    };
    files::write_new(&out.join(RUNS), &serde_json::to_vec_pretty(&of)?)?;
    let [one, other] = places;
    Ok(Collected { baseline: one, candidate: other, pairs: baseline.into_keys().collect(), left_out })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::run::example;

    fn run(lab: &Lab, arm: &str, block: u32, outcome: Outcome, patch: Option<&str>) {
        let mut run = example(arm, 1000.0);
        run.experiment = Some("EXP-0002".into());
        run.task = Some("EP-01".into());
        (run.block, run.repetition, run.outcome) = (block, block, outcome);
        let folder = lab.run(&run.run_id);
        std::fs::create_dir_all(&folder).unwrap();
        if let Some(patch) = patch {
            std::fs::write(folder.join("work.patch"), patch).unwrap();
        }
        run.write(&folder).unwrap();
    }

    #[test]
    fn what_both_delivered_is_there_and_the_rest_is_said() {
        let home = tempfile::tempdir().unwrap();
        let lab = Lab::open(home.path()).unwrap();
        run(&lab, "A", 0, Outcome::Accepted, Some("one"));
        run(&lab, "C", 0, Outcome::Rejected { failed: vec!["tests".into()] }, Some("two"));
        run(&lab, "A", 1, Outcome::Accepted, Some("three"));
        run(&lab, "C", 1, Outcome::TimedOut, Some("half"));
        run(&lab, "A", 2, Outcome::Accepted, Some("four"));
        let text = "id = \"EXP-0002\"\ntitle = \"t\"\nline = \"prompts\"\nhypothesis = \"h\"\nimpact = \"low\"\n\
                    owner = \"o\"\nrollback = \"r\"\nmetrics = { primary = \"tvc_ms\" }\n\
                    workload = { kind = \"claude\", tasks = [\"EP-01\"] }\n\
                    decision = { review = true, criteria = [\"safe: no secret gets out\"] }\n\
                    arm = [{ name = \"A\", role = \"baseline\" }, { name = \"C\" }]\n";
        std::fs::create_dir_all(lab.experiments()).unwrap();
        std::fs::write(lab.experiments().join("EXP-0002.toml"), text).unwrap();
        // Without a record it goes on, and is nobody's.
        std::fs::create_dir_all(lab.runs().join("r-now")).unwrap();
        let out = home.path().join("work");
        let id: ExperimentId = "EXP-0002".into();
        let made = collect(&lab, &id, ["A", "C"], &out).unwrap();
        assert_eq!(made.pairs, ["EP-01-000"]);
        assert_eq!(std::fs::read_to_string(made.candidate.join("EP-01-000/work.patch")).unwrap(), "two");
        assert!(made.left_out["EP-01-001"].contains("`C`: it delivered nothing"), "{made:?}");
        assert!(made.left_out["EP-01-002"].contains("nobody ran it"), "{made:?}");

        // It is what a review takes.
        let side = |name, folder| crate::review::Side { name, folder };
        let key = home.path().join("private/key.toml");
        let packets = home.path().join("packets");
        let ready = crate::review::prepare(side("A", &made.baseline), side("C", &made.candidate), &packets, &key, 7);
        assert_eq!(ready.unwrap().packets, 1);
        // The criteria are those of the experiment, for whoever fills the sheet and in the key.
        let sheet: crate::review::Sheet = lab_core::read_toml(&packets.join("sheet.toml")).unwrap();
        assert_eq!(sheet.packets[0].scores[0].criterion, "safe: no secret gets out");
        let key: crate::review::Key = lab_core::read_toml(&key).unwrap();
        assert_eq!((key.criteria.len(), key.rubric), (1, sheet.rubric));

        assert!(collect(&lab, &id, ["A", "C"], &out).is_err(), "nothing is written over");
        let nobody = collect(&lab, &id, ["A", "B"], &home.path().join("other")).unwrap_err().to_string();
        assert!(nobody.contains("no run of the arm `B`") && nobody.contains("`C`"), "{nobody}");
    }
}
