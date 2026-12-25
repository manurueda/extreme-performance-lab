//! How one run ended.

use crate::clock::Stamp;
use crate::environment::Environment;
use crate::event::Usage;
use crate::id::{ExperimentId, RunId, TaskId};
use crate::observed::Observed;
use crate::task::Split;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The version of the record that we write.
pub const VERSION: u32 = 1;

/// How the work of a run ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Outcome {
    /// Every check passed. Only this one has a time to verified completion.
    Accepted,
    /// It was delivered, and these checks say no.
    Rejected {
        /// Their names in the task.
        failed: Vec<String>,
    },
    /// The time that was fixed before the run went by.
    TimedOut,
    /// There is nothing to check, because Claude Code or the preparation failed.
    Failed {
        /// What happened, in words.
        why: String,
    },
    /// We stopped it ourselves: the machine was full, the service said stop, something that the arm offers does not
    /// start here, or somebody pressed Ctrl-C.
    Stopped {
        /// What happened, in words.
        why: String,
    },
}

impl Outcome {
    /// Whether the work was accepted.
    pub fn accepted(&self) -> bool {
        matches!(self, Self::Accepted)
    }

    /// Whether it says something about the arm. What we stopped ourselves says nothing, and is counted apart.
    pub fn counts(&self) -> bool {
        !matches!(self, Self::Stopped { .. })
    }

    /// One word for a table.
    pub fn word(&self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::Rejected { .. } => "rejected",
            Self::TimedOut => "timed out",
            Self::Failed { .. } => "failed",
            Self::Stopped { .. } => "stopped",
        }
    }
}

/// Where the numbers come from. They are never mixed in one table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dataset {
    /// The real provider did the thinking.
    #[default]
    Real,
    /// Our simulated provider did, so it says nothing about the quality of the work or the speed of the model. It is
    /// good for what surrounds the model.
    Simulated,
    /// Somebody made it up to show what a report looks like.
    Demo,
}

impl std::fmt::Display for Dataset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.pad(match self {
            Self::Real => "real",
            Self::Simulated => "simulated",
            Self::Demo => "demo",
        })
    }
}

/// Whether the caches had something before the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cache {
    /// Nothing that a run before could have left.
    Cold,
    /// Something had run before.
    #[default]
    Warm,
}

/// Whether a rule of the experiment was kept. It says nothing about whether the work was accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleWas {
    /// It was.
    Kept,
    /// It was not.
    Broken,
    /// This work had nothing to do with it.
    DoesNotApply,
}

impl std::fmt::Display for RuleWas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.pad(match self {
            Self::Kept => "kept",
            Self::Broken => "broken",
            Self::DoesNotApply => "does not apply",
        })
    }
}

/// One run, whole. `run.json` in its folder has this, and the raw events are next to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunRecord {
    /// The version of the record: [`VERSION`].
    pub v: u32,
    /// Its name.
    pub run_id: RunId,
    /// Where the numbers come from.
    pub dataset: Dataset,
    /// Of which experiment, if it is of one.
    pub experiment: Option<ExperimentId>,
    /// The arm of the experiment.
    pub arm: String,
    /// The task, if there was one.
    pub task: Option<TaskId>,
    /// Whether that task is for developing or is kept apart.
    pub split: Option<Split>,
    /// Which block it was in. Runs of one block are close in time.
    pub block: u32,
    /// Which repetition of its arm.
    pub repetition: u32,
    /// Its place in the order in which all of them ran.
    pub order: u32,
    /// Whether the caches had something.
    pub cache: Cache,
    /// How many ran at the same time, with this one.
    pub copies: u32,
    /// When it began: t0 if there was a prompt.
    pub started: Stamp,
    /// Where it ran.
    pub environment: Environment,
    /// How it ended.
    pub outcome: Outcome,
    /// The time that it had, fixed before it began. A run that was not accepted took at least this long, as far as
    /// comparing goes.
    pub horizon_ms: f64,
    /// t1 − t0: from the prompt until every check has passed. Only if the work was accepted.
    pub tvc_ms: Option<f64>,
    /// From the prompt until Claude Code first said that it had finished.
    pub first_delivery_ms: Option<f64>,
    /// What the checks took, all together.
    pub validation_ms: Option<f64>,
    /// All the tokens, of all the agents.
    pub usage: Observed<Usage>,
    /// What it cost, as Claude Code estimates it.
    pub cost_usd: Observed<f64>,
    /// Everything else that was worked out, by its name in `docs/metrics.md`.
    pub metrics: BTreeMap<String, Observed<f64>>,
    /// Why it cannot be compared with the others, if it cannot: another model, fast mode, another version. A run with
    /// something here stays in the records and out of the statistics, and the report says how many there are.
    pub problems: Vec<String>,
    /// The checks of its task that nobody may break, however fast they are. They count as critical in every experiment,
    /// also in one that does not name them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub critical: Vec<String>,
    /// The rules of the experiment, by name, and whether each one was kept.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rules: BTreeMap<String, Observed<RuleWas>>,
    /// The files with the raw results, next to the record, and the SHA-256 of each. Some are not there any more: see
    /// [`RunRecord::gone`].
    pub files: BTreeMap<String, String>,
    /// Those of `files` that went when the run ended, because they had the conversation, and how many bytes each had. If
    /// the lab encrypts, `NAME.age` is there in the place of `NAME`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub gone: BTreeMap<String, u64>,
}

impl RunRecord {
    /// Whether it goes into the statistics.
    pub fn valid(&self) -> bool {
        self.problems.is_empty() && self.outcome.counts()
    }

    /// How long it took, in milliseconds, from what the record says. The time of a run that was not accepted is not
    /// always in there, and then nobody knows.
    pub fn took_ms(&self) -> Option<f64> {
        let metric = |name: &str| self.metrics.get(name).and_then(|value| value.value().copied());
        let delivered = self.first_delivery_ms.map(|first| first + self.validation_ms.unwrap_or_default());
        let known = [self.tvc_ms, delivered, metric("wall_ms"), metric("ran_ms")];
        let whole = (self.outcome == Outcome::TimedOut).then_some(self.horizon_ms);
        known.into_iter().chain([whole]).flatten().filter(|ms| ms.is_finite() && *ms >= 0.0).max_by(f64::total_cmp)
    }

    /// The time until the work was right, or the horizon if it never was, and whether it was. This is what the
    /// restricted mean needs.
    pub fn restricted(&self) -> (f64, bool) {
        match self.tvc_ms {
            Some(time) if self.outcome.accepted() && time <= self.horizon_ms => (time, true),
            _ => (self.horizon_ms, false),
        }
    }

    /// Reads the record in the folder of a run.
    pub fn read(folder: &std::path::Path) -> Result<Self, crate::Error> {
        let path = folder.join("run.json");
        let text = std::fs::read_to_string(&path).map_err(|source| crate::Error::file(&path, source))?;
        let record: Self = serde_json::from_str(&text).map_err(|problem| crate::Error::content(&path, problem))?;
        if record.v > VERSION {
            return Err(crate::Error::content(&path, format!("version {} is newer than this program", record.v)));
        }
        Ok(record)
    }

    /// Writes the record in the folder of a run, whole or not at all.
    pub fn write(&self, folder: &std::path::Path) -> Result<(), crate::Error> {
        let path = folder.join("run.json");
        let mut text = serde_json::to_string_pretty(self).map_err(|problem| crate::Error::content(&path, problem))?;
        text.push('\n');
        crate::jsonl::replace(&path, text.as_bytes())
    }
}

/// For the tests of whoever uses these records: an accepted run that took this long, with everything else empty.
pub fn example(arm: &str, tvc_ms: f64) -> RunRecord {
    use crate::clock::{Clock, ManualClock};
    RunRecord {
        v: VERSION,
        run_id: RunId::fresh(),
        dataset: Dataset::Demo,
        experiment: None,
        arm: arm.to_owned(),
        task: None,
        split: None,
        block: 0,
        repetition: 0,
        order: 0,
        cache: Cache::Warm,
        copies: 1,
        started: ManualClock::new().now(),
        environment: Environment::default(),
        outcome: Outcome::Accepted,
        horizon_ms: 3_600_000.0,
        tvc_ms: Some(tvc_ms),
        first_delivery_ms: None,
        validation_ms: None,
        usage: Observed::unknown("an example"),
        cost_usd: Observed::unknown("an example"),
        metrics: BTreeMap::new(),
        problems: Vec::new(),
        critical: Vec::new(),
        rules: BTreeMap::new(),
        files: BTreeMap::new(),
        gone: BTreeMap::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_is_never_a_fast_run() {
        let mut run = example("A", 1000.0);
        assert_eq!(run.restricted(), (1000.0, true));
        run.outcome = Outcome::Rejected { failed: vec!["hidden tests".into()] };
        assert_eq!(run.restricted(), (3_600_000.0, false));
        run.outcome = Outcome::TimedOut;
        assert_eq!(run.restricted(), (3_600_000.0, false));
        assert!(run.valid());
        run.outcome = Outcome::Stopped { why: "Ctrl-C".into() };
        assert!(!run.valid());
    }

    #[test]
    fn a_record_comes_back_as_it_was() {
        let folder = tempfile::tempdir().unwrap();
        let mut run = example("B", 12.5);
        run.metrics.insert("agents_peak".into(), Observed::estimated(48.0, "overlap"));
        run.critical = vec!["on the disk".into()];
        run.gone.insert("claude.stream.jsonl".into(), 12);
        run.rules.insert("a test comes with it".into(), Observed::Known(RuleWas::DoesNotApply));
        run.rules.insert("says what is missing".into(), Observed::unknown("the command cannot be started"));
        run.write(folder.path()).unwrap();
        assert_eq!(RunRecord::read(folder.path()).unwrap(), run);
        // Records from before these checks were written down are good too.
        let mut old: serde_json::Value = serde_json::to_value(&run).unwrap();
        for new in ["critical", "gone", "rules"] {
            old.as_object_mut().unwrap().remove(new);
        }
        let expected = RunRecord { critical: Vec::new(), gone: BTreeMap::new(), rules: BTreeMap::new(), ..run };
        assert_eq!(serde_json::from_value::<RunRecord>(old).unwrap(), expected);
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_record_of_tomorrow_is_not_misread() {
        let folder = tempfile::tempdir().unwrap();
        let run = RunRecord { v: VERSION + 1, ..example("B", 1.0) };
        run.write(folder.path()).unwrap();
        assert!(RunRecord::read(folder.path()).unwrap_err().to_string().contains("newer"));
    }
}
