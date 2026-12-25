//! The life of an experiment: one file for each thing that happened, `decisions/EXP-0001/0001.json` and so on.
//!
//! Nobody writes one again. Each has the SHA-256 of the one before, so a change in the middle breaks what comes after
//! it, and when it is read, every step is checked again: a file that somebody wrote by hand cannot skip one either.
//!
//! ```text
//! proposed → baseline → measured → reproduced → approved → adopted → rolled back
//!     └───────────┴──────────┴───────────┴──→ rejected
//! ```
//!
//! What is measured can be measured again at any time, and then what comes after it has to be done again too.

use crate::Refused;
use crate::touches::Touches;
use anyhow::{Context, Result, ensure};
use jiff::Timestamp;
use lab_core::environment::{Environment, UserFolder};
use lab_core::folder::{Folder, Kind};
use lab_core::lab::Lab;
use lab_core::private::sha256;
use lab_core::run::Dataset;
use lab_core::task::Split;
use lab_core::{ExperimentId, HostId, RunId};
use lab_stats::decide::Reason;
use lab_stats::{Answer, Interval};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::path::PathBuf;

/// The version of the files that we write.
pub const VERSION: u32 = 1;
/// The largest file that we read. One with 10,000 runs has less.
const LARGEST: u64 = 16 << 20;

/// Something that happened to an experiment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// The version of the file: [`VERSION`].
    pub v: u32,
    /// Which experiment.
    pub experiment: ExperimentId,
    /// Its place: 1, 2, 3…
    pub number: u32,
    /// The SHA-256 of the file before. Only the first one has none.
    pub before: Option<String>,
    /// When it was written down.
    pub at: Timestamp,
    /// Who did it, as they call themselves.
    pub by: String,
    /// The fingerprint of what was fixed in the experiment at that moment: see [`fingerprint`].
    pub fixed: String,
    /// What whoever did it wants to say.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// What happened.
    pub step: Step,
}

/// What happened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Step {
    /// Somebody said what they want to know and what would convince them. Runs from before do not count.
    Proposed {
        /// Each part that is fixed from now on, and its SHA-256.
        parts: BTreeMap<String, String>,
    },
    /// The baseline ran often enough.
    Baseline {
        /// With which runs.
        evidence: Evidence,
    },
    /// The candidate was compared with the baseline.
    Measured(Comparison),
    /// Somebody else, or another computer, did it again with other runs.
    Reproduced(Comparison),
    /// A person has seen it and wants it.
    Approved {
        /// The arm that they want.
        arm: String,
        /// The SHA-256 of the change set that they have seen. No other one can be adopted.
        change: String,
        /// What it touches that wants a yes of its own, and got one.
        #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
        touches: BTreeSet<Touches>,
        /// Whether they know that no critical check looked at it, as far as anybody can tell.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        unchecked: bool,
        /// What was in place already, and they know that nobody has measured together with it.
        #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
        apart: BTreeSet<ExperimentId>,
    },
    /// A person does not want it. This is an answer too, and stays.
    Rejected {
        /// Why.
        why: String,
    },
    /// Its files are in place.
    Adopted {
        /// Where, without saying whose.
        target: String,
        /// The SHA-256 of the change set.
        change: String,
        /// Which files.
        files: Vec<PathBuf>,
    },
    /// What there was before is there again.
    RolledBack {
        /// Why.
        why: String,
        /// Whether somebody had changed the files since, and it was done all the same.
        forced: bool,
    },
}

/// The runs behind something.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    /// Where the numbers come from.
    pub dataset: Dataset,
    /// The computers where they ran.
    pub hosts: BTreeSet<HostId>,
    /// Where they ran, as the first one says, without what changes by itself.
    pub environment: Environment,
    /// Every run that was looked at, also those that failed or do not count.
    pub runs: Vec<RunMark>,
    /// In how many blocks.
    pub blocks: usize,
    /// When the first of them began. Files from before this was written down do not say it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub began: Option<Timestamp>,
    /// Which folders of the user those that count read. Nothing if one of them does not say it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_folders: Option<BTreeSet<UserFolder>>,
    /// How many critical checks looked at their work. Files from before this was written down do not say it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub critical: Option<usize>,
    /// What whoever reads it has to know: runs that were left out, for example.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// One run, so that anybody can see that it is still the same.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunMark {
    /// Its name.
    pub run: RunId,
    /// Its arm.
    pub arm: String,
    /// How it ended, in a word.
    pub outcome: String,
    /// Whether it is in the statistics.
    pub counts: bool,
    /// The SHA-256 of its `run.json`, which has those of its raw results.
    pub sha256: String,
}

/// The candidate against the baseline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Comparison {
    /// The candidate.
    pub arm: String,
    /// With which runs.
    pub evidence: Evidence,
    /// What they say, for each half of the tasks.
    pub found: Vec<Found>,
}

/// What the runs over one half of the tasks say.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Found {
    /// Which half. Nothing if it is a program and not a task.
    pub split: Option<Split>,
    /// What the thresholds of the experiment say to do.
    pub answer: Answer,
    /// Everything that was asked, and whether it holds.
    pub reasons: Vec<Reason>,
    /// The improvement of the primary metric, as a part of the baseline.
    pub improvement: Option<Interval>,
    /// The rate of accepted work of the candidate, minus the one of the baseline.
    pub quality: Option<Interval>,
    /// Accepted runs of the baseline, and all of them.
    pub baseline: (usize, usize),
    /// Accepted runs of the candidate, and all of them.
    pub candidate: (usize, usize),
    /// What whoever reads it has to know.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

impl Comparison {
    /// What decides: the tasks to develop with, or the program. Only if there is neither, the reserved ones.
    pub fn main(&self) -> Option<&Found> {
        self.found.iter().find(|one| one.split != Some(Split::Reserved)).or(self.found.first())
    }

    /// What the reserved tasks say, if they ran.
    pub fn reserved(&self) -> Option<&Found> {
        self.found.iter().find(|one| one.split == Some(Split::Reserved))
    }
}

impl Step {
    /// In a few words.
    pub fn word(&self) -> &'static str {
        match self {
            Self::Proposed { .. } => "proposed",
            Self::Baseline { .. } => "baseline measured",
            Self::Measured(_) => "measured",
            Self::Reproduced(_) => "reproduced",
            Self::Approved { .. } => "approved",
            Self::Rejected { .. } => "rejected",
            Self::Adopted { .. } => "adopted",
            Self::RolledBack { .. } => "rolled back",
        }
    }

    /// The runs behind it, if it has any.
    pub fn evidence(&self) -> Option<&Evidence> {
        match self {
            Self::Baseline { evidence } => Some(evidence),
            Self::Measured(found) | Self::Reproduced(found) => Some(&found.evidence),
            _ => None,
        }
    }
}

/// How far an experiment has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stand {
    /// There is a file, and nobody has proposed it.
    Written,
    /// What would convince us is fixed.
    Proposed,
    /// The baseline is there.
    Baseline,
    /// It was compared.
    Measured,
    /// Somebody else did it again.
    Reproduced,
    /// A person wants it.
    Approved,
    /// It is in place.
    Adopted,
    /// It was in place, and is not any more.
    RolledBack,
    /// A person does not want it.
    Rejected,
}

impl std::fmt::Display for Stand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.pad(match self {
            Self::Written => "written",
            Self::Proposed => "proposed",
            Self::Baseline => "baseline",
            Self::Measured => "measured",
            Self::Reproduced => "reproduced",
            Self::Approved => "approved",
            Self::Adopted => "adopted",
            Self::RolledBack => "rolled back",
            Self::Rejected => "rejected",
        })
    }
}

/// One fingerprint for everything that is fixed.
pub fn fingerprint(parts: &BTreeMap<String, String>) -> String {
    let all: String = parts.iter().map(|(name, print)| format!("{name:?}={print}\n")).collect();
    sha256(all.as_bytes())
}

/// Everything that happened to one experiment.
#[derive(Debug, Clone, Default)]
pub struct Life {
    /// From the first to the last.
    pub entries: Vec<Entry>,
    /// Why it cannot be trusted. Then nobody adds anything.
    pub problems: Vec<String>,
    last: Option<String>,
}

impl Life {
    /// Reads and checks everything that is written about an experiment.
    pub fn read(lab: &Lab, id: &ExperimentId) -> Result<Self> {
        let mut life = Self::default();
        let said = || lab.decisions().join(id.as_str()).display().to_string();
        let folder = match Folder::open(lab.root()).and_then(|root| root.enter("decisions")?.enter(id.as_str())) {
            Ok(folder) => folder,
            Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => return Ok(life),
            Err(problem) => return Err(problem).with_context(said),
        };
        for (name, kind) in folder.entries().with_context(said)? {
            let name = name.to_string_lossy().into_owned();
            // One that was being written when somebody pulled the plug.
            if name.starts_with('.') {
                continue;
            }
            let number = life.entries.len() as u32 + 1;
            if kind != Kind::File || name != file_name(number) {
                life.problems.push(format!("{name} should be {}", file_name(number)));
                break;
            }
            let mut bytes = Vec::new();
            folder.read(&name).and_then(|file| file.take(LARGEST).read_to_end(&mut bytes)).with_context(said)?;
            match serde_json::from_slice::<Entry>(&bytes) {
                Ok(entry) => life.take(entry, &bytes, id, number),
                Err(problem) => {
                    life.problems.push(format!("{name} cannot be read: {problem}"));
                    break;
                }
            }
        }
        Ok(life)
    }

    /// Checks one and puts it at the end.
    fn take(&mut self, entry: Entry, bytes: &[u8], id: &ExperimentId, number: u32) {
        let name = file_name(number);
        let mut say = |problem: &str| self.problems.push(format!("{name} {problem}"));
        if entry.v > VERSION {
            say("was written by a newer cc-lab");
        }
        if entry.experiment != *id || entry.number != number {
            say("is not of this place");
        }
        if entry.before != self.last {
            say("does not follow from the one before: one of the two was changed after it was written");
        }
        for missing in missing(&self.entries, &entry) {
            say(&format!("skips something: {missing}"));
        }
        self.last = Some(sha256(bytes));
        self.entries.push(entry);
    }

    /// How far it has come.
    pub fn stand(&self) -> Stand {
        stand(&self.entries)
    }

    /// When it was proposed as it is now. Runs from before do not count.
    pub fn proposed(&self) -> Option<&Entry> {
        self.last_of(|step| matches!(step, Step::Proposed { .. }))
    }

    /// The last entry of this kind.
    pub fn last_of(&self, kind: impl Fn(&Step) -> bool) -> Option<&Entry> {
        self.entries.iter().rev().find(|entry| kind(&entry.step))
    }

    /// Which parts are not as they were when it was proposed.
    pub fn edited(&self, now: &BTreeMap<String, String>) -> Vec<String> {
        let Some(Entry { step: Step::Proposed { parts }, .. }) = self.proposed() else { return Vec::new() };
        let names: BTreeSet<_> = parts.keys().chain(now.keys()).collect();
        names.into_iter().filter(|name| parts.get(*name) != now.get(*name)).cloned().collect()
    }

    /// What is missing before this can happen, as the experiment is now.
    pub fn missing_for(&self, step: &Step, by: &str, id: &ExperimentId, now: &BTreeMap<String, String>) -> Vec<String> {
        if !self.problems.is_empty() {
            return self.problems.iter().map(|problem| format!("the register is broken: {problem}")).collect();
        }
        let mut all = Vec::new();
        let edited = self.edited(now);
        // Whoever goes back or says no does not have to mend anything first.
        let minds = !matches!(step, Step::Proposed { .. } | Step::Rejected { .. } | Step::RolledBack { .. });
        if minds && !edited.is_empty() {
            let measured = self.entries.iter().any(|entry| entry.step.evidence().is_some());
            let way_out = if measured {
                format!("write it as it was, or begin another one: `cc-lab experiments new --from {id}`")
            } else {
                format!("propose it again: `cc-lab propose {id}`")
            };
            all.push(format!("`{}` changed after it was proposed: {way_out}", edited.join("`, `")));
        }
        all.extend(missing(&self.entries, &self.draft(step.clone(), by, id, now, "")));
        all
    }

    fn draft(&self, step: Step, by: &str, id: &ExperimentId, now: &BTreeMap<String, String>, note: &str) -> Entry {
        let fixed = match (&step, self.entries.last()) {
            // These two may happen to an experiment that somebody has edited.
            (Step::Rejected { .. } | Step::RolledBack { .. }, Some(last)) => last.fixed.clone(),
            _ => fingerprint(now),
        };
        Entry {
            v: VERSION,
            experiment: id.clone(),
            number: self.entries.len() as u32 + 1,
            before: self.last.clone(),
            at: Timestamp::now(),
            by: by.trim().to_owned(),
            fixed,
            note: note.trim().to_owned(),
            step,
        }
    }

    /// Writes down that something happened, if nothing is missing for it.
    pub fn add(
        &mut self,
        lab: &Lab,
        id: &ExperimentId,
        now: &BTreeMap<String, String>,
        step: Step,
        by: &str,
        note: &str,
    ) -> Result<&Entry> {
        ensure!(!by.trim().is_empty(), "nobody says who does it: --by NAME");
        Refused::unless_empty(format!("{id} is not {}", step.word()), self.missing_for(&step, by, id, now))?;
        let entry = self.draft(step, by, id, now, note);
        let mut text = serde_json::to_string_pretty(&entry)?;
        text.push('\n');
        // What nobody could read again must not get in: a number without end, for example, that JSON does not have.
        let again: Entry = serde_json::from_str(&text).context("this could not be read again")?;
        ensure!(again == entry, "this would not be read again as it is");

        let name = file_name(entry.number);
        let path = lab.decisions().join(id.as_str()).join(&name);
        let written = || -> std::io::Result<()> {
            let folder =
                Folder::open(lab.root())?.enter_or_make("decisions", 0o755)?.enter_or_make(id.as_str(), 0o755)?;
            let fresh = format!(".{name}.{}", RunId::fresh());
            let mut file = folder.create(&fresh, 0o644)?;
            // Unlike a change of name, this fails if somebody else was faster.
            let done = file
                .write_all(text.as_bytes())
                .and_then(|()| file.sync_all())
                .and_then(|()| folder.also_called(&fresh, &name));
            let _ = folder.unlink(&fresh);
            done?;
            let _ = folder.sync();
            Ok(())
        };
        written().with_context(|| path.display().to_string())?;
        self.last = Some(sha256(text.as_bytes()));
        self.entries.push(entry);
        self.entries.last().context("it was just put there")
    }
}

fn file_name(number: u32) -> String {
    format!("{number:04}.json")
}

fn stand(entries: &[Entry]) -> Stand {
    entries.iter().fold(Stand::Written, |stand, entry| match entry.step {
        // What is in place stays there while somebody measures it again.
        Step::Baseline { .. } | Step::Measured(_) | Step::Reproduced(_) if stand == Stand::Adopted => stand,
        Step::Proposed { .. } => Stand::Proposed,
        Step::Baseline { .. } => Stand::Baseline,
        Step::Measured(_) => Stand::Measured,
        Step::Reproduced(_) => Stand::Reproduced,
        Step::Approved { .. } => Stand::Approved,
        Step::Rejected { .. } => Stand::Rejected,
        Step::Adopted { .. } => Stand::Adopted,
        Step::RolledBack { .. } => Stand::RolledBack,
    })
}

/// Whether two names are of the same person, as far as anybody can tell from a name.
pub fn same_person(one: &str, other: &str) -> bool {
    one.trim().to_lowercase() == other.trim().to_lowercase()
}

/// Whether the second one is of somebody else: another person, or other computers.
fn somebody_else(first: &Entry, again: &Entry) -> bool {
    let hosts = |entry: &Entry| entry.step.evidence().map(|found| found.hosts.clone()).unwrap_or_default();
    let (one, two) = (hosts(first), hosts(again));
    let elsewhere = !one.is_empty() && !two.is_empty() && one.is_disjoint(&two);
    elsewhere || !same_person(&first.by, &again.by)
}

/// What is missing before `next` can happen. Everything, and not only the first thing.
fn missing(before: &[Entry], next: &Entry) -> Vec<String> {
    let id = &next.experiment;
    let stand = stand(before);
    let last = |kind: fn(&Step) -> bool| before.iter().rposition(|entry| kind(&entry.step));
    if matches!(next.step, Step::Proposed { .. }) {
        let only = before.iter().all(|entry| matches!(entry.step, Step::Proposed { .. }));
        return if only { Vec::new() } else { vec![format!("it was proposed, and its life has begun: it is {stand}")] };
    }
    if stand == Stand::Rejected {
        return vec![format!(
            "it was rejected, and that stays. Begin another one: `cc-lab experiments new --from {id}`"
        )];
    }
    let Some(proposed) = last(|step| matches!(step, Step::Proposed { .. })) else {
        return vec![format!("it has not been proposed: `cc-lab propose {id}`")];
    };
    let mut all = Vec::new();
    if before[proposed].fixed != next.fixed && !matches!(next.step, Step::Rejected { .. } | Step::RolledBack { .. }) {
        all.push("it is not the experiment that was proposed".to_owned());
    }
    let baseline = last(|step| matches!(step, Step::Baseline { .. }));
    let measured = last(|step| matches!(step, Step::Measured(_)));
    let no_baseline = || format!("it has no baseline: `cc-lab baseline {id}`");
    match &next.step {
        Step::Proposed { .. } | Step::Baseline { .. } => {}
        Step::Measured(_) => {
            if baseline.is_none() {
                all.push(no_baseline());
            }
        }
        Step::Reproduced(again) => match (baseline, measured) {
            (None, _) => all.push(no_baseline()),
            (Some(baseline), Some(measured)) if measured > baseline => {
                all.extend(not_again(&before[measured], next, again));
            }
            _ => all.push(format!("there is nothing to reproduce: `cc-lab measured {id}`")),
        },
        Step::Approved { arm, .. } => {
            if stand == Stand::Adopted {
                all.push("it is adopted already".to_owned());
            }
            if baseline.is_none() {
                all.push(no_baseline());
            }
            all.extend(not_shown(before, baseline, measured, arm, id));
        }
        Step::Rejected { .. } => {
            if stand == Stand::Adopted {
                all.push(format!("it is adopted, and has to go back first: `cc-lab rollback {id}`"));
            }
        }
        Step::Adopted { change, .. } => match before.last().map(|entry| &entry.step) {
            Some(Step::Approved { change: seen, .. }) => {
                if seen != change {
                    all.push("the change set is not the one that was approved".to_owned());
                }
            }
            _ if stand == Stand::Adopted => all.push("it is adopted already".to_owned()),
            _ => {
                let approved = last(|step| matches!(step, Step::Approved { .. })).is_some();
                if baseline.is_none() {
                    all.push(no_baseline());
                }
                // Whatever an approval would need is missing here too.
                let arm = measured.and_then(|at| match &before[at].step {
                    Step::Measured(found) => Some(found.arm.clone()),
                    _ => None,
                });
                all.extend(not_shown(before, baseline, measured, &arm.unwrap_or_default(), id));
                let again = if approved { " again, because something has happened since" } else { "" };
                all.push(format!("a person has to approve it{again}: `cc-lab approve {id}`"));
            }
        },
        Step::RolledBack { .. } => {
            if stand != Stand::Adopted {
                all.push("it is not adopted".to_owned());
            }
        }
    }
    all
}

/// Why this is not the same thing done again by somebody else.
fn not_again(first: &Entry, next: &Entry, again: &Comparison) -> Vec<String> {
    let mut all = Vec::new();
    if let Step::Measured(found) = &first.step {
        if found.arm != again.arm {
            all.push(format!("what was measured is `{}`, and this is `{}`", found.arm, again.arm));
        }
        let theirs: BTreeSet<_> = found.evidence.runs.iter().map(|run| &run.run).collect();
        let shared = again.evidence.runs.iter().filter(|run| theirs.contains(&run.run)).count();
        if shared > 0 {
            all.push(format!("{shared} of these runs are the ones that were measured, and they have to be others"));
        }
    }
    if !somebody_else(first, next) {
        all.push(format!("it has to be on another computer, or by somebody who is not {}", first.by));
    }
    all
}

/// What the measurements do not show, and an approval needs.
fn not_shown(
    before: &[Entry],
    baseline: Option<usize>,
    measured: Option<usize>,
    arm: &str,
    id: &ExperimentId,
) -> Vec<String> {
    let mut all = Vec::new();
    let Some((place, Step::Measured(first))) = measured.map(|at| (at, &before[at].step)) else {
        return vec![
            format!("it has not been measured: `cc-lab measured {id}`"),
            format!("nobody else has reproduced it: `cc-lab reproduced {id} --by NAME`"),
        ];
    };
    if baseline.is_some_and(|baseline| baseline > place) {
        all.push(format!("the baseline is newer than what was compared with it: `cc-lab measured {id}`"));
    }
    if first.arm != arm {
        all.push(format!("what was measured is `{}`, and not `{arm}`", first.arm));
    }
    let again = before[place..].iter().rev().find_map(|entry| match &entry.step {
        Step::Reproduced(again) => Some(again),
        _ => None,
    });
    for (who, found) in [("the measurement", Some(first)), ("the reproduction", again)] {
        let Some(found) = found else {
            all.push(format!("nobody else has reproduced it: `cc-lab reproduced {id} --by NAME`"));
            continue;
        };
        if found.evidence.dataset != Dataset::Real {
            all.push(format!("{who} has {} numbers, and only real ones count here", found.evidence.dataset));
        }
        match found.main() {
            Some(main) if main.answer == Answer::Adopt => {}
            Some(main) => all.push(format!("{who} does not say `adopt`: it says `{}`", main.answer)),
            None => all.push(format!("{who} says nothing")),
        }
        if found.reserved().is_some_and(|found| found.answer == Answer::Reject) {
            all.push(format!("{who} says `reject` for the reserved tasks"));
        }
    }
    if ![Some(first), again].into_iter().flatten().any(|found| found.reserved().is_some()) {
        all.push(format!("it has not run over the reserved tasks: `cc-bench run {id} --reserved`"));
    }
    all
}

/// Everything that happened to this experiment in a line each, for whoever looks for something.
pub fn words(life: &Life) -> impl Iterator<Item = &str> {
    life.entries.iter().flat_map(|entry| {
        let why = match &entry.step {
            Step::Rejected { why } | Step::RolledBack { why, .. } => why.as_str(),
            _ => "",
        };
        [entry.note.as_str(), entry.by.as_str(), why]
    })
}

/// For the tests of whoever uses lives: runs that say this.
#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn evidence(host: &str, runs: &[&str]) -> Evidence {
        Evidence {
            dataset: Dataset::Real,
            hosts: [HostId::from(host)].into(),
            environment: Environment { host: Some(host.into()), ..Environment::default() },
            runs: runs
                .iter()
                .map(|run| RunMark {
                    run: (*run).into(),
                    arm: "C".into(),
                    outcome: "accepted".into(),
                    counts: true,
                    sha256: "00".into(),
                })
                .collect(),
            blocks: 5,
            began: None,
            user_folders: None,
            critical: None,
            notes: Vec::new(),
        }
    }

    pub(crate) fn found(split: Option<Split>, answer: Answer) -> Found {
        Found {
            split,
            answer,
            reasons: Vec::new(),
            improvement: None,
            quality: None,
            baseline: (5, 5),
            candidate: (5, 5),
            notes: Vec::new(),
        }
    }

    pub(crate) fn comparison(host: &str, runs: &[&str], answer: Answer, reserved: Option<Answer>) -> Comparison {
        let mut all = vec![found(Some(Split::Development), answer)];
        all.extend(reserved.map(|answer| found(Some(Split::Reserved), answer)));
        Comparison { arm: "C".into(), evidence: evidence(host, runs), found: all }
    }

    pub(crate) fn place() -> (tempfile::TempDir, Lab, ExperimentId) {
        let folder = tempfile::tempdir().unwrap();
        let lab = Lab::open(folder.path()).unwrap();
        (folder, lab, "EXP-0001".into())
    }

    pub(crate) fn parts() -> BTreeMap<String, String> {
        [("decision".to_owned(), "1".to_owned())].into()
    }

    fn approved() -> Step {
        Step::Approved {
            arm: "C".into(),
            change: "abc".into(),
            touches: BTreeSet::new(),
            unchecked: false,
            apart: BTreeSet::new(),
        }
    }

    fn adopted() -> Step {
        Step::Adopted { target: "~/x".into(), change: "abc".into(), files: vec!["a".into()] }
    }

    /// Every step until it is approved.
    pub(crate) fn whole() -> Vec<(Step, &'static str)> {
        vec![
            (Step::Proposed { parts: parts() }, "ada"),
            (Step::Baseline { evidence: evidence("h-1", &["r-0"]) }, "ada"),
            (Step::Measured(comparison("h-1", &["r-1"], Answer::Adopt, Some(Answer::NotEnough))), "ada"),
            (Step::Reproduced(comparison("h-2", &["r-2"], Answer::Adopt, None)), "ada"),
            (approved(), "grace"),
        ]
    }

    fn add(life: &mut Life, lab: &Lab, id: &ExperimentId, step: Step, by: &str) -> Result<(), Vec<String>> {
        match life.add(lab, id, &parts(), step, by, "") {
            Ok(_) => Ok(()),
            Err(problem) => Err(problem.downcast::<Refused>().unwrap().missing),
        }
    }

    #[test]
    fn a_whole_life_can_be_read_again() {
        let (_folder, lab, id) = place();
        let mut life = Life::default();
        let more = [(adopted(), "grace"), (Step::RolledBack { why: "slow".into(), forced: false }, "grace")];
        for (step, by) in whole().into_iter().chain(more) {
            add(&mut life, &lab, &id, step, by).unwrap();
        }
        let again = Life::read(&lab, &id).unwrap();
        assert_eq!(again.problems, Vec::<String>::new());
        assert_eq!(again.entries, life.entries);
        assert_eq!(again.stand(), Stand::RolledBack);
        // An approval is for once.
        let missing = add(&mut life, &lab, &id, adopted(), "grace").unwrap_err();
        assert!(missing.iter().any(|one| one.contains("approve it again")), "{missing:?}");
        add(&mut life, &lab, &id, approved(), "grace").unwrap();
        add(&mut life, &lab, &id, adopted(), "grace").unwrap();
    }

    #[test]
    fn no_step_can_be_skipped_and_it_says_which_is_missing() {
        let steps = whole();
        let words = [
            "has not been proposed",
            "has no baseline",
            "has not been measured",
            "nobody else has reproduced it",
            "has to approve it",
        ];
        for (skipped, word) in words.into_iter().enumerate() {
            let (_folder, lab, id) = place();
            let mut life = Life::default();
            for (at, (step, by)) in steps.iter().enumerate() {
                // Whatever comes after the one that is missing does not get in, so it is missing too.
                if at != skipped {
                    let _ = add(&mut life, &lab, &id, step.clone(), by);
                }
            }
            let missing = add(&mut life, &lab, &id, adopted(), "grace").unwrap_err();
            assert!(missing.iter().any(|one| one.contains(word)), "{skipped}: {missing:?}");
            assert_eq!(life.entries.len(), skipped, "nothing else got in");
        }
    }

    #[test]
    fn an_approval_needs_everything_to_say_yes() {
        let simulated = |mut one: Comparison| {
            one.evidence.dataset = Dataset::Simulated;
            one
        };
        let good = || comparison("h-1", &["r-1"], Answer::Adopt, Some(Answer::Adopt));
        let again = || comparison("h-2", &["r-2"], Answer::Adopt, None);
        for (first, second, why) in [
            (comparison("h-1", &["r-1"], Answer::NotEnough, Some(Answer::Adopt)), again(), "it says `not enough`"),
            (good(), comparison("h-2", &["r-2"], Answer::Reject, None), "the reproduction does not say `adopt`"),
            (comparison("h-1", &["r-1"], Answer::Adopt, None), again(), "over the reserved tasks"),
            (comparison("h-1", &["r-1"], Answer::Adopt, Some(Answer::Reject)), again(), "for the reserved tasks"),
            (simulated(good()), again(), "simulated numbers"),
        ] {
            let (_folder, lab, id) = place();
            let mut life = Life::default();
            for (step, by) in whole().into_iter().take(2) {
                add(&mut life, &lab, &id, step, by).unwrap();
            }
            add(&mut life, &lab, &id, Step::Measured(first), "ada").unwrap();
            add(&mut life, &lab, &id, Step::Reproduced(second), "ada").unwrap();
            let missing = add(&mut life, &lab, &id, approved(), "grace").unwrap_err();
            assert_eq!(missing.len(), 1, "{missing:?}");
            assert!(missing[0].contains(why), "{missing:?}");
            // To say no is always possible, and it is the end.
            add(&mut life, &lab, &id, Step::Rejected { why: "no".into() }, "grace").unwrap();
            assert_eq!(life.stand(), Stand::Rejected);
            assert!(add(&mut life, &lab, &id, approved(), "grace").unwrap_err()[0].contains("was rejected"));
        }
    }

    #[test]
    fn to_reproduce_is_for_somebody_else_with_other_runs() {
        let (_folder, lab, id) = place();
        let mut life = Life::default();
        for (step, by) in whole().into_iter().take(3) {
            add(&mut life, &lab, &id, step, by).unwrap();
        }
        let again = |host, run: &str| Step::Reproduced(comparison(host, &[run], Answer::Adopt, None));
        assert!(add(&mut life, &lab, &id, again("h-1", "r-2"), " Ada ").unwrap_err()[0].contains("not ada"));
        assert!(add(&mut life, &lab, &id, again("h-2", "r-1"), "ada").unwrap_err()[0].contains("have to be others"));
        add(&mut life, &lab, &id, again("h-1", "r-2"), "grace").unwrap();
    }

    #[test]
    fn a_newer_baseline_asks_for_the_rest_again() {
        let (_folder, lab, id) = place();
        let mut life = Life::default();
        for (step, by) in whole() {
            add(&mut life, &lab, &id, step, by).unwrap();
        }
        add(&mut life, &lab, &id, Step::Baseline { evidence: evidence("h-1", &["r-9"]) }, "ada").unwrap();
        let missing = add(&mut life, &lab, &id, adopted(), "grace").unwrap_err();
        assert!(missing.iter().any(|one| one.contains("baseline is newer")), "{missing:?}");
    }

    #[test]
    fn what_was_fixed_cannot_change_after_it() {
        let (_folder, lab, id) = place();
        let mut life = Life::default();
        let mut steps = whole().into_iter();
        let (step, by) = steps.next().unwrap();
        add(&mut life, &lab, &id, step, by).unwrap();
        let mut looser = parts();
        looser.insert("decision".into(), "2".into());
        let (step, by) = steps.next().unwrap();
        let refused = life.missing_for(&step, by, &id, &looser);
        assert!(refused[0].contains("`decision` changed") && refused[0].contains("propose it again"), "{refused:?}");
        add(&mut life, &lab, &id, step, by).unwrap();
        let (step, by) = steps.next().unwrap();
        let refused = life.missing_for(&step, by, &id, &looser);
        assert!(refused[0].contains("--from EXP-0001"), "{refused:?}");
        // It can still be left.
        life.add(&lab, &id, &looser, Step::Rejected { why: "no".into() }, "grace", "").unwrap();
        assert_eq!(Life::read(&lab, &id).unwrap().problems, Vec::<String>::new());
    }

    #[test]
    fn nobody_rewrites_what_happened() {
        let (_folder, lab, id) = place();
        let mut life = Life::default();
        for (step, by) in whole() {
            add(&mut life, &lab, &id, step, by).unwrap();
        }
        let folder = lab.decisions().join("EXP-0001");
        let change = |name: &str, from: &str, to: &str| {
            let path = folder.join(name);
            let before = std::fs::read_to_string(&path).unwrap();
            assert!(before.contains(from), "{before}");
            std::fs::write(&path, before.replace(from, to)).unwrap();
            let problems = Life::read(&lab, &id).unwrap().problems;
            std::fs::write(&path, before).unwrap();
            problems
        };
        assert!(change("0003.json", "\"r-1\"", "\"r-7\"")[0].contains("0004.json does not follow"));
        assert!(change("0002.json", "\"number\": 2", "\"number\": 3")[0].contains("not of this place"));
        // The last one has nobody after it, and still cannot say what does not follow.
        assert!(change("0005.json", "\"arm\": \"C\"", "\"arm\": \"D\"")[0].contains("not `D`"));
        assert!(change("0005.json", "\"is\"", "\"si\"")[0].contains("cannot be read"));

        std::fs::rename(folder.join("0005.json"), folder.join("0006.json")).unwrap();
        let mut broken = Life::read(&lab, &id).unwrap();
        assert_eq!(broken.problems, ["0006.json should be 0005.json"]);
        assert!(add(&mut broken, &lab, &id, approved(), "grace").unwrap_err()[0].contains("is broken"));
    }

    #[test]
    fn of_two_at_once_only_one_gets_in() {
        let (_folder, lab, id) = place();
        let propose = || {
            let step = Step::Proposed { parts: parts() };
            Life::default().add(&lab, &id, &parts(), step, "ada", "").map(|_| ()).is_ok()
        };
        let good = std::thread::scope(|scope| {
            let all: Vec<_> = (0..8).map(|_| scope.spawn(propose)).collect();
            all.into_iter().map(|one| one.join().unwrap()).filter(|good| *good).count()
        });
        assert_eq!(good, 1);
        assert_eq!(std::fs::read_dir(lab.decisions().join("EXP-0001")).unwrap().count(), 1);
    }
}
