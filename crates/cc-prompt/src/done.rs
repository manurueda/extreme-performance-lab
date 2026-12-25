//! Reviews that somebody has done, kept in the lab, and what is still missing.
//!
//! [`collect`](mod@crate::collect) knows of which runs the work is, and leaves it next to the two folders ([`Of`]). The key
//! of the review takes it from there, and when the sheets are opened the answer goes into `data/reviews/`. So an
//! experiment that wants a review (`decision.review`) can say whether each pair of runs was looked at, and what came out.

use crate::collect::{delivered, name};
use crate::files;
use crate::review::{Judged, Key, Opened, Sheet, Which, rubric};
use anyhow::{Context, Result, ensure};
use jiff::Timestamp;
use lab_core::experiment::{Decision, Experiment, Role};
use lab_core::lab::Lab;
use lab_core::run::RunRecord;
use lab_core::{ExperimentId, RunId, TaskId};
use lab_stats::{Interval, wilson};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Where [`collect`](crate::collect::collect) says of which runs the work is, next to the folders of the two arms.
pub const RUNS: &str = "runs.json";
/// The version of what is kept.
const VERSION: u32 = 1;
/// No review is larger.
const LARGEST: u64 = 64 << 20;

/// Of which runs some work is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Of {
    /// Of which experiment.
    pub experiment: ExperimentId,
    /// The arms: the baseline and the other one.
    pub arms: [String; 2],
    /// Runs that delivered something and have no patch any more. Nobody can look at them.
    #[serde(default)]
    pub without_patch: Vec<RunId>,
    /// What the experiment wants its work to be judged by.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub criteria: Vec<String>,
    /// The run of each arm, by the name that its work has.
    pub runs: BTreeMap<String, [RunId; 2]>,
    /// The task of each one, by the same name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tasks: BTreeMap<String, TaskId>,
}

impl Of {
    /// What is next to these two folders. Nothing if they are not of a lab.
    pub(crate) fn beside(baseline: &Path, candidate: &Path) -> Result<Option<Self>> {
        let (Some(one), Some(other)) = (baseline.parent(), candidate.parent()) else { return Ok(None) };
        let path = one.join(RUNS);
        if one != other || !path.is_file() {
            return Ok(None);
        }
        let about = || path.display().to_string();
        Ok(Some(serde_json::from_slice(&files::read(&path, LARGEST)?).with_context(about)?))
    }
}

/// Whose work was the better one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Better {
    /// That of the baseline.
    Baseline,
    /// That of the other one.
    Candidate,
    /// Neither, or both were equal to the last byte.
    Neither,
}

/// A review whose sheets were opened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Done {
    /// The version of this.
    pub v: u32,
    /// Which review.
    pub review: String,
    /// The fingerprint of the criteria that everybody judged by. Files from before there were any have none.
    #[serde(default)]
    pub rubric: String,
    /// Of which runs.
    pub of: Of,
    /// When it was opened.
    pub at: Timestamp,
    /// Who looked, by the name that they wrote in the sheet.
    pub reviewers: Vec<String>,
    /// What came out of each pair, by the name that both had.
    pub better: BTreeMap<String, Better>,
    /// All that [`open`](crate::review::open) said.
    pub opened: Opened,
}

fn folder(lab: &Lab, experiment: &ExperimentId) -> Result<PathBuf> {
    let id = experiment.as_str();
    let good = !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    ensure!(good, "`{id}` is not the name of an experiment");
    Ok(lab.data().join("reviews").join(id))
}

/// Keeps what a review said in the lab where its runs are, and says where. Nothing if it is not about runs. The same
/// review opened again, with more sheets, takes the place of what it said before.
pub fn keep(lab: &Lab, key: &Key, sheets: &[Sheet], opened: &Opened) -> Result<Option<PathBuf>> {
    let Some(of) = &key.of else { return Ok(None) };
    let is_here = |run: &RunId| lab.run(run).join("run.json").is_file();
    ensure!(
        of.runs.values().flatten().any(is_here),
        "the runs of this review are not in {}: say with --lab where they are",
        lab.root().display()
    );
    ensure!(key.review.bytes().all(|byte| byte.is_ascii_hexdigit()), "`{}` is not the name of a review", key.review);
    let mut better: BTreeMap<String, Better> =
        key.identical.iter().map(|name| (name.clone(), Better::Neither)).collect();
    for (hidden, (name, which)) in key.packets.iter().zip(&opened.packets) {
        let whose = match which {
            Which::Same => Better::Neither,
            which if *which == hidden.candidate => Better::Candidate,
            _ => Better::Baseline,
        };
        better.insert(name.clone(), whose);
    }
    let done = Done {
        v: VERSION,
        review: key.review.clone(),
        rubric: key.rubric.clone(),
        of: of.clone(),
        at: Timestamp::now(),
        reviewers: sheets.iter().map(|sheet| sheet.reviewer.trim().to_owned()).collect(),
        better,
        opened: opened.clone(),
    };
    let path = folder(lab, &of.experiment)?.join(format!("{}.json", key.review));
    std::fs::create_dir_all(path.parent().unwrap_or(lab.root())).with_context(|| path.display().to_string())?;
    lab_core::jsonl::replace(&path, &serde_json::to_vec_pretty(&done)?)?;
    Ok(Some(path))
}

/// The reviews of an experiment that are in the lab, the oldest first.
pub fn kept(lab: &Lab, experiment: &ExperimentId) -> Result<Vec<Done>> {
    let folder = folder(lab, experiment)?;
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let mut all = Vec::new();
    for entry in std::fs::read_dir(&folder).with_context(|| folder.display().to_string())? {
        let path = entry?.path();
        if path.extension().is_none_or(|ending| ending != "json") {
            continue;
        }
        let done: Done = serde_json::from_slice(&files::read(&path, LARGEST)?)
            .with_context(|| format!("the review {} makes no sense", path.display()))?;
        ensure!(done.v <= VERSION, "the review {} is newer than this program", path.display());
        all.push(done);
    }
    all.sort_by(|one, other| (one.at, &one.review).cmp(&(other.at, &other.review)));
    Ok(all)
}

/// Which arms are looked at next to each other: the baseline and each candidate. If nobody proposes anything, the
/// baseline and how things are today.
pub fn wanted(experiment: &Experiment) -> Result<Vec<[String; 2]>> {
    let arms = lab_stats::design::arms(experiment)?;
    let named = |role: Role| arms.iter().filter(move |one| one.arm.role == role).map(|one| one.arm.name.clone());
    let baseline = named(Role::Baseline).next().context("the experiment has no baseline")?;
    let mut others: Vec<String> = named(Role::Candidate).collect();
    if others.is_empty() {
        others = named(Role::Current).collect();
    }
    Ok(others.into_iter().map(|other| [baseline.clone(), other]).collect())
}

/// How far the review of two arms has come.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct State {
    /// The baseline and the other one.
    pub arms: [String; 2],
    /// How many pairs of runs there are where both delivered something.
    pub pairs: usize,
    /// The names of those that nobody has looked at yet.
    pub missing: Vec<String>,
    /// How many of them nobody can look at, because there is no patch.
    pub without_patch: usize,
    /// How often the work of the baseline was better.
    pub baseline_better: usize,
    /// How often that of the other one.
    pub candidate_better: usize,
    /// How often neither.
    pub draws: usize,
    /// How often it was the other one, when one of them was better.
    pub preferred: Option<Interval>,
    /// The mean score of each arm by each criterion, over the pairs that were looked at and not identical.
    pub criteria: Vec<Judged>,
    /// How many people looked at most.
    pub reviewers: usize,
    /// Of which experiment they are.
    #[serde(skip)]
    experiment: Option<ExperimentId>,
}

/// How far the review of these two arms has come with these runs. A pair counts with what the last review said of it,
/// and only if it was of the same two runs and by the criteria of the experiment.
pub fn state<'a>(
    runs: impl IntoIterator<Item = &'a RunRecord>,
    arms: &[String; 2],
    done: &[Done],
    decision: &Decision,
) -> State {
    let mut runs: Vec<&RunRecord> = runs.into_iter().filter(|run| delivered(run).is_ok()).collect();
    // As `collect` does: of two with the same name, the last one.
    runs.sort_by(|one, other| (one.started.utc, &one.run_id).cmp(&(other.started.utc, &other.run_id)));
    let mut work: [BTreeMap<String, &RunId>; 2] = Default::default();
    for run in &runs {
        if let (Some(side), Some(name)) = (arms.iter().position(|arm| *arm == run.arm), name(run)) {
            work[side].insert(name, &run.run_id);
        }
    }
    let [baseline, other] = &work;
    let criteria = decision.criteria();
    let by = rubric(&criteria);
    let of_these: Vec<&Done> = done.iter().filter(|done| done.of.arms == *arms && done.rubric == by).collect();
    let gone: BTreeSet<&RunId> = of_these.iter().flat_map(|done| &done.of.without_patch).collect();
    let mut state = State {
        arms: arms.clone(),
        pairs: 0,
        missing: Vec::new(),
        without_patch: 0,
        baseline_better: 0,
        candidate_better: 0,
        draws: 0,
        preferred: None,
        criteria: Vec::new(),
        reviewers: 0,
        experiment: runs.first().and_then(|run| run.experiment.clone()),
    };
    let mut scores: Vec<&Vec<[f64; 2]>> = Vec::new();
    for (name, one) in baseline {
        let Some(two) = other.get(name) else { continue };
        state.pairs += 1;
        let is_it = |done: &&&Done| done.of.runs.get(name).is_some_and(|[a, b]| a == *one && b == *two);
        let found = of_these.iter().rev().filter(is_it).find_map(|done| Some((done, done.better.get(name)?)));
        match found {
            Some((done, better)) => {
                state.reviewers = state.reviewers.max(done.reviewers.len());
                let place = done.opened.packets.iter().position(|(packet, _)| packet == name);
                scores.extend(place.and_then(|place| done.opened.scores.get(place)));
                match better {
                    Better::Baseline => state.baseline_better += 1,
                    Better::Candidate => state.candidate_better += 1,
                    Better::Neither => state.draws += 1,
                }
            }
            None if gone.contains(one) || gone.contains(two) => state.without_patch += 1,
            None => state.missing.push(name.clone()),
        }
    }
    let decided = state.candidate_better + state.baseline_better;
    state.preferred = wilson(state.candidate_better as u64, decided as u64, decision.confidence);
    for (at, criterion) in criteria.into_iter().enumerate() {
        let of = |side: usize| scores.iter().filter_map(|pair| Some(pair.get(at)?[side])).collect::<Vec<_>>();
        let [baseline, candidate] = [of(0), of(1)];
        if !baseline.is_empty() {
            let [baseline, candidate] = [baseline, candidate].map(|side| lab_stats::describe::mean(&side));
            state.criteria.push(Judged { criterion, baseline, candidate, difference: None });
        }
    }
    state
}

impl State {
    /// How many pairs somebody has looked at.
    pub fn looked(&self) -> usize {
        self.baseline_better + self.candidate_better + self.draws
    }

    /// Whether somebody has looked, and nothing is left to look at.
    pub fn is_done(&self) -> bool {
        self.missing.is_empty() && self.looked() > 0
    }

    /// For people, in one sentence or two. It names nobody.
    pub fn say(&self) -> String {
        let [baseline, other] = &self.arms;
        let looked = self.looked();
        let mut text = format!("The blind review of `{other}` against `{baseline}`");
        if self.pairs == 0 {
            return text + " has nothing to look at yet: no pair of runs where both delivered something.";
        }
        if self.missing.is_empty() {
            text += &format!(" is done: {looked} of {} pairs", self.pairs);
        } else {
            text += &format!(" is MISSING for {} of {} pairs", self.missing.len(), self.pairs);
        }
        if self.without_patch > 0 {
            text += &format!(", and {} have no patch to look at", self.without_patch);
        }
        text += ".";
        if looked > 0 {
            text += &format!(
                " `{other}` was better {} times, `{baseline}` {} times, and neither {} times",
                self.candidate_better, self.baseline_better, self.draws
            );
            if let Some(one) = &self.preferred {
                let says = if one.low > 0.5 {
                    format!("`{other}` is preferred")
                } else if one.high < 0.5 {
                    format!("`{baseline}` is preferred")
                } else {
                    "that does not say which one is better".to_owned()
                };
                let percent = |part: f64| format!("{:.0}%", part * 100.0);
                text += &format!(
                    ". When one was better, it was `{other}` {} of the times (from {} to {}): {says}",
                    percent(one.estimate),
                    percent(one.low),
                    percent(one.high)
                );
            }
            text += ".";
            if !self.criteria.is_empty() {
                let each = |one: &Judged| format!("{} {:.1} and {:.1}", one.word(), one.baseline, one.candidate);
                let each: Vec<_> = self.criteria.iter().map(each).collect();
                text += &format!(" From 1 to 5, `{baseline}` and `{other}`: {}.", each.join(", "));
            }
        }
        if let Some(command) = self.command() {
            text += &format!(" Next: `{command}`");
        }
        text
    }

    /// The command that begins what is missing. Nothing if nothing is.
    pub fn command(&self) -> Option<String> {
        let experiment = self.experiment.as_ref().filter(|_| !self.missing.is_empty())?;
        let [baseline, other] = self.arms.each_ref().map(|arm| quoted(arm));
        Some(format!("cc-prompt review collect {experiment} --baseline {baseline} --candidate {other} --out work"))
    }
}

/// A word as a shell wants it.
fn quoted(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::{self, Side};
    use lab_core::run::{Outcome, example};

    const ARMS: [&str; 2] = ["A", "it's C"];

    struct Home {
        folder: tempfile::TempDir,
        lab: Lab,
        runs: Vec<RunRecord>,
        decision: Decision,
    }

    impl Home {
        /// So many blocks where the candidate writes `good` and the baseline `bad`. In the first one both write the same.
        fn new(blocks: u32) -> Self {
            let folder = tempfile::tempdir().unwrap();
            let lab = Lab::open(folder.path()).unwrap();
            let mut home = Self { folder, lab, runs: Vec::new(), decision: Decision::default() };
            (0..blocks).for_each(|block| home.block(block, Some("bad"), Some("good")));
            home
        }

        fn block(&mut self, block: u32, one: Option<&str>, two: Option<&str>) {
            for (arm, text) in ARMS.into_iter().zip([one, two]) {
                let mut run = example(arm, 1000.0);
                run.experiment = Some("EXP-0002".into());
                run.task = Some("EP-01".into());
                (run.block, run.repetition) = (block, block);
                std::fs::create_dir_all(self.lab.run(&run.run_id)).unwrap();
                if let Some(text) = text {
                    let text = if block == 0 { "equal".to_owned() } else { format!("{text} {block}") };
                    std::fs::write(self.lab.run(&run.run_id).join("work.patch"), text).unwrap();
                }
                run.write(&self.lab.run(&run.run_id)).unwrap();
                self.runs.push(run);
            }
        }

        fn state(&self) -> State {
            let done = kept(&self.lab, &"EXP-0002".into()).unwrap();
            state(&self.runs, &ARMS.map(str::to_owned), &done, &self.decision)
        }

        /// The whole way: `collect`, `make`, somebody who likes what is good, and `open`.
        fn review(&self, name: &str) -> PathBuf {
            let at = |what: &str| self.folder.path().join(format!("{name}/{what}"));
            let made = crate::collect::collect(&self.lab, &"EXP-0002".into(), ARMS, &at("work")).unwrap();
            let side = |name, folder| Side { name, folder };
            let (one, two) = (side(ARMS[0], &made.baseline), side(ARMS[1], &made.candidate));
            review::prepare(one, two, &at("packets"), &at("key.toml"), 7).unwrap();
            let key: Key = lab_core::read_toml(&at("key.toml")).unwrap();
            let mut sheet: Sheet = lab_core::read_toml(&at("packets/sheet.toml")).unwrap();
            for row in &mut sheet.packets {
                let one = std::fs::read_to_string(at(&format!("packets/packets/{:03}/one/work.patch", row.number)));
                let good = one.unwrap().starts_with("good");
                row.better = if good { "one" } else { "two" }.to_owned();
                assert_eq!(row.task, "EP-01");
                row.scores.iter_mut().for_each(|by| (by.one, by.two) = if good { (5.0, 3.0) } else { (3.0, 5.0) });
            }
            let opened = review::open(&key, &[sheet.clone()], 0.95).unwrap();
            keep(&self.lab, &key, &[sheet], &opened).unwrap().unwrap()
        }
    }

    #[test]
    fn a_review_is_missing_then_done_and_then_missing_for_what_is_new() {
        let mut home = Home::new(9);
        let before = home.state();
        assert_eq!((before.pairs, before.missing.len(), before.is_done()), (9, 9, false));
        assert!(before.say().contains("MISSING for 9 of 9 pairs"), "{}", before.say());
        let command = before.command().unwrap();
        assert!(command.ends_with(r"EXP-0002 --baseline 'A' --candidate 'it'\''s C' --out work"), "{command}");

        let path = home.review("first");
        assert!(path.starts_with(home.lab.data().join("reviews/EXP-0002")), "{}", path.display());
        let done = home.state();
        assert!(done.is_done() && done.command().is_none());
        assert_eq!((done.candidate_better, done.baseline_better, done.draws, done.reviewers), (8, 0, 1, 1));
        assert!(done.say().contains("`it's C` is preferred"), "{}", done.say());
        assert!(done.say().contains("`A` and `it's C`: correct 3.0 and 5.0, complete 3.0 and 5.0"), "{}", done.say());
        // Somebody wants other criteria, so what was judged by the ones of before does not answer it.
        home.decision.criteria = vec!["short".into()];
        assert_eq!((home.state().missing.len(), home.state().looked()), (9, 0));
        home.decision.criteria.clear();

        // Another block, and one whose work is not there any more.
        home.block(9, Some("bad"), Some("good"));
        home.block(10, Some("bad"), None);
        assert_eq!(home.state().missing, ["EP-01-009", "EP-01-010"]);
        home.review("second");
        let all = home.state();
        assert!(all.is_done() && all.say().contains("1 have no patch"), "{}", all.say());
        assert_eq!((all.pairs, all.candidate_better, all.without_patch), (11, 9, 1));
        // Whoever failed delivered nothing, and nobody has to look at it.
        home.runs[2].outcome = Outcome::TimedOut;
        assert_eq!(home.state().pairs, 10);
    }

    /// The key and the sheet were written by the version before there were criteria, and then a person filled the sheet in.
    #[test]
    fn a_review_from_before_there_were_criteria_opens_and_does_not_answer_an_experiment() {
        let key: Key = toml::from_str(include_str!("../tests/data/before-criteria/key.toml")).unwrap();
        let sheet: Sheet = toml::from_str(include_str!("../tests/data/before-criteria/sheet.toml")).unwrap();
        let mut home = Home::new(4);
        let of = key.of.clone().unwrap();
        for (at, run) in home.runs.iter_mut().enumerate() {
            run.run_id = of.runs[&name(run).unwrap()][at % 2].clone();
            std::fs::create_dir_all(home.lab.run(&run.run_id)).unwrap();
            run.write(&home.lab.run(&run.run_id)).unwrap();
        }
        let opened = review::open(&key, std::slice::from_ref(&sheet), 0.95).unwrap();
        assert_eq!((opened.candidate_better, opened.baseline_better, opened.draws), (3, 0, 1));
        // Two of the packets have scores: 4 and 2, and 4.5 and 3.
        assert_eq!(opened.score_difference.unwrap().estimate, 1.75);
        assert!(opened.criteria.is_empty() && opened.does_not_count.is_some());

        assert!(keep(&home.lab, &key, std::slice::from_ref(&sheet), &opened).unwrap().is_some());
        assert_eq!(kept(&home.lab, &"EXP-0002".into()).unwrap()[0].opened, opened);
        assert_eq!((home.state().missing.len(), home.state().looked()), (4, 0));

        // What it asked is still asked, and nothing of now goes in between.
        let mut half = sheet.clone();
        half.packets[1].better.clear();
        assert!(review::open(&key, &[half], 0.95).unwrap_err().to_string().contains("not full"));
        let other = Sheet { rubric: rubric(&home.decision.criteria()), ..sheet.clone() };
        assert!(review::open(&key, &[other], 0.95).unwrap_err().to_string().contains("other criteria"));
        let now = Key { criteria: home.decision.criteria(), rubric: rubric(&home.decision.criteria()), ..key };
        assert!(review::open(&now, &[sheet], 0.95).is_err());
    }

    #[test]
    fn what_is_not_of_this_lab_or_is_broken_is_no_review() {
        let home = Home::new(2);
        let path = home.review("first");
        let key: Key = lab_core::read_toml(&home.folder.path().join("first/key.toml")).unwrap();
        let done = kept(&home.lab, &"EXP-0002".into()).unwrap().remove(0);
        let other = tempfile::tempdir().unwrap();
        let other = Lab::open(other.path()).unwrap();
        assert!(keep(&other, &key, &[], &done.opened).unwrap_err().to_string().contains("--lab"));
        // Two folders that are of no lab are reviewed as always, and nothing is kept.
        assert_eq!(keep(&home.lab, &Key { of: None, ..key }, &[], &done.opened).unwrap(), None);
        assert_eq!(kept(&home.lab, &"EXP-0009".into()).unwrap(), []);
        assert!(kept(&home.lab, &"../EXP".into()).is_err());
        std::fs::write(&path, "{").unwrap();
        assert!(kept(&home.lab, &"EXP-0002".into()).unwrap_err().to_string().contains("makes no sense"));
    }

    #[test]
    fn a_candidate_is_looked_at_next_to_the_baseline_and_today_only_without_one() {
        let of = |roles: [&str; 2]| {
            let text = format!(
                "id = \"EXP-0001\"\ntitle = \"t\"\nline = \"prompts\"\nhypothesis = \"h\"\nimpact = \"low\"\n\
                 owner = \"o\"\nrollback = \"r\"\nworkload = {{ kind = \"claude\", tasks = [\"EP-01\"] }}\n\
                 metrics = {{ primary = \"tvc_ms\" }}\n[[arm]]\nname = \"A\"\nrole = \"baseline\"\n\
                 [[arm]]\nname = \"B\"\nrole = \"{}\"\n[[arm]]\nname = \"C\"\nrole = \"{}\"\n",
                roles[0], roles[1]
            );
            wanted(&toml::from_str(&text).unwrap()).unwrap()
        };
        assert_eq!(of(["current", "candidate"]), [["A", "C"]]);
        assert_eq!(of(["current", "current"]), [["A", "B"], ["A", "C"]]);
    }
}
