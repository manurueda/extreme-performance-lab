//! Each arm by how many of its runs went at once: when the machine or the service has no more to give, and what whoever
//! waits notices of it.

use crate::doc::Table;
use crate::experiment::goodput;
use crate::say;
use anyhow::Result;
use lab_core::event::Source;
use lab_core::experiment::Role;
use lab_core::run::{Outcome, RunRecord};
use lab_core::{Observed, RunId};
use lab_stats::compare::{self, TaskKey};
use lab_stats::describe::{median, percentile, samples_needed};
use lab_store::{Raw, Store};
use lab_trace::{Edge, Trace};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// What an arm did with so many runs at once. It says when the machine or the service has no more to give.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AtOnce {
    /// The arm.
    pub arm: String,
    /// How many ran at once.
    pub copies: u32,
    /// Runs that count.
    pub runs: usize,
    /// Those that were accepted.
    pub accepted: usize,
    /// Accepted runs for each hour that they took.
    pub goodput_per_h: Observed<f64>,
    /// Tokens written in each second by all that ran at once, together.
    pub tps_together: Observed<f64>,
    /// From sending a request to the end of its answer.
    pub request_ms: Latency,
    /// From sending a request to its first event.
    pub ttft_ms: Latency,
    /// The median of the metric that decides, in accepted runs.
    pub median: Option<f64>,
    /// The median of others, over all the runs that count and say it, failures too.
    pub others: BTreeMap<String, f64>,
}

/// How long the requests of all the runs of a level took, each request as one sample.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Latency {
    /// How many requests say it.
    pub samples: usize,
    /// The middle one.
    pub p50: Observed<f64>,
    /// Only with 20 requests or more.
    pub p95: Observed<f64>,
}

/// Where an arm got no further, although the experiment has more levels.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct End {
    /// The arm.
    pub arm: String,
    /// The task, and how its caches were.
    pub task: String,
    /// With how many at once.
    pub copies: u32,
    /// What was seen there.
    pub why: String,
    /// In how many blocks.
    pub blocks: usize,
}

/// What the runs say that somebody left where a climb was over: with how many at once that was seen.
const ENDED: &str = "climb_ended_at_copies";

/// What tells who has no more to give: the service or the machine.
const FULL: [&str; 7] = [
    "throttled",
    "backoff_ms",
    "cpu_ratio",
    "memory_used_bytes",
    "swap_used_bytes",
    "memory_pressure_worst",
    "thermal_worst",
];

/// The requests of a run that got their answer.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Requests {
    /// How long each one took, with whatever was tried again.
    whole_ms: Vec<f64>,
    /// How long until the first event, and who says it.
    first_ms: Vec<(f64, Source)>,
    /// Whether one of the ends of some request was worked out, because nobody says it.
    guessed: bool,
}

impl Requests {
    fn of(trace: &Trace) -> Self {
        let mut found = Self::default();
        for request in trace.timeline.requests.iter().filter(|request| !request.failed) {
            let piece = trace.timeline.pieces.get(request.piece);
            // One that nobody saw end took as long as whatever was around it.
            if let Some(piece) = piece.filter(|piece| piece.begin_is != Edge::Open && piece.end_is != Edge::Open) {
                found.whole_ms.push(piece.end_ns.saturating_sub(piece.begin_ns) as f64 / 1e6);
                found.guessed |= !piece.sure();
            }
            found.first_ms.extend(request.ttft_ms);
        }
        found
    }
}

/// How many ran at once, in the runs that count.
fn levels(runs: &[RunRecord]) -> BTreeSet<u32> {
    runs.iter().filter(|run| run.valid()).map(|run| run.copies).collect()
}

/// The requests of these runs, from their events. Nothing if all of them ran with as many at once, because then nobody
/// asks. Runs whose events are not here any more are not in the answer.
pub fn requests(store: &Store, runs: &[RunRecord]) -> Result<BTreeMap<RunId, Requests>> {
    let mut found = BTreeMap::new();
    if levels(runs).len() < 2 {
        return Ok(found);
    }
    for run in runs.iter().filter(|run| run.valid()) {
        if store.state(&run.run_id)?.0 == Raw::Here {
            found.insert(run.run_id.clone(), Requests::of(&Trace::of(&store.events(&run.run_id)?)));
        }
    }
    Ok(found)
}

/// Each arm by how many ran at once. Nothing if it was always the same number.
pub fn at_once(
    names: &[(String, Option<Role>)],
    runs: &[RunRecord],
    requests: &BTreeMap<RunId, Requests>,
    metric: &str,
) -> Vec<AtOnce> {
    let levels = levels(runs);
    if levels.len() < 2 {
        return Vec::new();
    }
    // Each source has its own idea of when an answer begins, so all the levels are of the one that saw most.
    let mut sources = BTreeMap::<u8, (usize, Source)>::new();
    for (_, source) in requests.values().flat_map(|one| &one.first_ms) {
        sources.entry(source.trust()).or_insert((0, *source)).0 += 1;
    }
    let source = sources.iter().max_by_key(|(trust, (count, _))| (*count, **trust)).map(|(_, (_, source))| *source);
    let mut found = Vec::new();
    for (arm, _) in names {
        for copies in &levels {
            let here: Vec<&RunRecord> =
                runs.iter().filter(|run| run.valid() && run.arm == *arm && run.copies == *copies).collect();
            if here.is_empty() {
                continue;
            }
            let values = |metric: &str, all: bool| {
                let of = here.iter().filter(|run| all || run.outcome.accepted());
                median(&of.filter_map(|run| compare::value(run, metric).value().copied()).collect::<Vec<_>>())
            };
            let others = FULL.iter().filter_map(|name| Some(((*name).to_owned(), values(name, true)?)));
            let told: Vec<&Requests> = here.iter().filter_map(|run| requests.get(&run.run_id)).collect();
            let first = |one: &&Requests| -> Vec<f64> {
                one.first_ms.iter().filter(|(_, by)| Some(*by) == source).map(|(ms, _)| *ms).collect()
            };
            let (of, guessed) = ((told.len(), here.len()), told.iter().any(|one| one.guessed));
            found.push(AtOnce {
                arm: arm.clone(),
                copies: *copies,
                runs: here.len(),
                accepted: here.iter().filter(|run| run.outcome.accepted()).count(),
                goodput_per_h: goodput(&here),
                tps_together: together(&here),
                request_ms: Latency::of(told.iter().flat_map(|one| one.whole_ms.clone()).collect(), of, guessed),
                ttft_ms: Latency::of(told.iter().flat_map(first).collect(), of, false),
                median: values(metric, false),
                others: others.collect(),
            });
        }
    }
    found
}

/// Where each arm got no further, and why, as the runs say it that whoever climbed left there.
pub fn ends(runs: &[RunRecord]) -> Vec<End> {
    let mut found = BTreeMap::<End, BTreeSet<u32>>::new();
    for run in runs {
        let at = run.metrics.get(ENDED).and_then(Observed::value);
        if let (Some(at), Outcome::Stopped { why }) = (at, &run.outcome) {
            let task = TaskKey { copies: 1, ..TaskKey::of(run) }.to_string();
            let end = End { arm: run.arm.clone(), task, copies: *at as u32, why: why.clone(), blocks: 0 };
            found.entry(end).or_default().insert(run.block);
        }
    }
    found.into_iter().map(|(end, blocks)| End { blocks: blocks.len(), ..end }).collect()
}

/// One climb of an arm: what it did, with everything but how many at once, and in which block.
type Place = (TaskKey, u32);

/// The first level that nobody tried in each climb that was over before its last one.
fn not_tried<'a>(runs: impl IntoIterator<Item = &'a RunRecord>) -> BTreeMap<Place, u32> {
    let mut found = BTreeMap::new();
    for run in runs.into_iter().filter(|run| run.metrics.contains_key(ENDED)) {
        let first = found.entry(place(run)).or_insert(run.copies);
        *first = run.copies.min(*first);
    }
    found
}

fn place(run: &RunRecord) -> Place {
    (TaskKey { copies: 1, ..TaskKey::of(run) }, run.block)
}

/// What two arms did in the levels that both of them tried in the same block, and how many runs that leaves out.
///
/// One arm goes no further where the machine or the service is at its worst. If the other one went on there, that bad
/// moment would count only against the one that can take more.
pub fn both_tried(arms: [Vec<&RunRecord>; 2]) -> ([Vec<&RunRecord>; 2], usize) {
    let over = not_tried(arms.iter().flatten().copied());
    let mut alone = 0;
    let both = arms.map(|mut runs| {
        runs.retain(|run| {
            let tried = over.get(&place(run)).is_none_or(|first| run.copies < *first);
            alone += usize::from(!tried && run.valid());
            tried
        });
        runs
    });
    (both, alone)
}

/// Whether some arm went further up than another one, so that all the runs of each are not of the same levels.
pub fn uneven(runs: &[RunRecord]) -> bool {
    let arms: BTreeSet<&str> = runs.iter().filter(|run| run.valid()).map(|run| run.arm.as_str()).collect();
    let ends: Vec<_> = arms.iter().map(|arm| not_tried(runs.iter().filter(|run| run.arm == *arm))).collect();
    ends.windows(2).any(|two| two[0] != two[1])
}

/// What all the runs that went at once wrote, by the time from when the first one began until the last one ended. The
/// groups of a level went one after another, so their times do add up.
fn together(here: &[&RunRecord]) -> Observed<f64> {
    let mut groups = BTreeMap::<(u32, u32), Vec<&RunRecord>>::new();
    for run in here {
        groups.entry((run.order, run.block)).or_default().push(run);
    }
    let all = groups.len();
    let (mut tokens, mut seconds, mut whole, mut guessed) = (0.0, 0.0, 0, false);
    for group in groups.values() {
        // If one of them does not say it, nobody knows what all of them did.
        let ends: Option<Vec<u64>> =
            group.iter().map(|run| Some(run.started.mono_ns.saturating_add((run.took_ms()? * 1e6) as u64))).collect();
        let written: Option<Vec<u64>> = group.iter().map(|run| Some(run.usage.value()?.output)).collect();
        let (Some(ends), Some(written)) = (ends, written) else { continue };
        let begins = group.iter().map(|run| run.started.mono_ns).min().unwrap_or_default();
        let took = ends.into_iter().max().unwrap_or_default().saturating_sub(begins);
        if group.len() != group[0].copies as usize || took == 0 {
            continue;
        }
        tokens += written.iter().sum::<u64>() as f64;
        seconds += took as f64 / 1e9;
        whole += 1;
        guessed |= group.iter().any(|run| !run.usage.is_known());
    }
    if whole == 0 {
        return Observed::unknown("in no group do all the runs count and say how long they took and what they wrote");
    }
    let speed = tokens / seconds;
    if whole < all {
        let how = format!("of {whole} of {all} groups: in the others some run does not count, or does not say it");
        return Observed::estimated(speed, how);
    }
    if guessed { Observed::estimated(speed, "some of the counts are estimates") } else { Observed::Known(speed) }
}

impl Latency {
    /// Of these requests, that come from so many of all the runs. Some of their ends can be a guess.
    fn of(samples: Vec<f64>, (told, runs): (usize, usize), guessed: bool) -> Self {
        let whose = |value: Observed<f64>| match value {
            Observed::Known(value) if told < runs => {
                Observed::estimated(value, format!("only {told} of {runs} runs still have their events here"))
            }
            Observed::Known(value) if guessed => {
                Observed::estimated(value, "nobody says when some of the requests began or ended")
            }
            other => other,
        };
        let nobody = if told == 0 { "no run has its events here" } else { "no request says it" };
        let p95 = if samples.is_empty() { Observed::unknown(nobody) } else { percentile(&samples, 0.95) };
        Self { samples: samples.len(), p50: whose(Observed::from_option(median(&samples), nobody)), p95: whose(p95) }
    }

    /// The p95, or how many requests there are of those that it needs.
    fn far(&self, metric: &str) -> String {
        match &self.p95 {
            Observed::Unknown(_) if self.samples > 0 => {
                format!("{} of {} requests", self.samples, samples_needed(0.95))
            }
            other => say::observed(metric, other),
        }
    }
}

/// The table for people of where it got no further.
pub fn ends_table(ends: &[End]) -> Table {
    let mut table = Table::new(&["arm", "task", ">at once", ">blocks", "why"]);
    for one in ends {
        let (copies, blocks) = (one.copies.to_string(), one.blocks.to_string());
        table.row(vec![one.arm.clone(), one.task.clone(), copies, blocks, one.why.clone()]);
    }
    table
}

/// The table for people. What only Claude Code has is not there if no level says it.
pub fn table(levels: &[AtOnce], metric: &str) -> Table {
    let mut table = Table::new(&["arm", ">at once", ">accepted", ">accepted/hour", ">median"]);
    let model = levels
        .iter()
        .any(|one| one.tps_together.value().is_some() || one.request_ms.samples > 0 || one.ttft_ms.samples > 0);
    if model {
        let names =
            ["tokens/s, all together", "request, median", "request, p95", "first event, median", "first event, p95"];
        table.columns.extend(names.map(|name| (name.to_owned(), true)));
    }
    table.columns.extend(FULL.map(|name| (name.to_owned(), true)));
    for one in levels {
        let number = |metric: &str, value: Option<f64>| {
            value.map_or_else(|| say::UNKNOWN.to_owned(), |value| say::number(metric, value))
        };
        let mut cells = vec![
            one.arm.clone(),
            one.copies.to_string(),
            format!("{} of {}", one.accepted, one.runs),
            say::observed("goodput_per_h", &one.goodput_per_h),
            number(metric, one.median),
        ];
        if model {
            cells.push(say::observed("tps_together", &one.tps_together));
            for (name, latency) in [("request_ms", &one.request_ms), ("ttft_ms", &one.ttft_ms)] {
                cells.extend([say::observed(name, &latency.p50), latency.far(name)]);
            }
        }
        cells.extend(FULL.map(|name| number(name, one.others.get(name).copied())));
        table.row(cells);
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::event::Usage;
    use lab_core::run::{Outcome, example};
    use std::time::Duration;

    /// A run of a group, that began so many seconds after the first one, took so many and wrote so much.
    fn one(order: u32, copies: u32, after: u64, took: f64, output: u64) -> RunRecord {
        let run = example("A", took * 1000.0);
        let usage = Observed::Known(Usage { output, ..Usage::default() });
        let started = run.started.plus(Duration::from_secs(after));
        RunRecord { order, block: order, copies, usage, started, ..run }
    }

    #[test]
    fn what_was_not_at_once_is_not_added_up() {
        // The first writes 100/s for ten seconds, and the second 100/s for another ten that begin five later. Together
        // that is 2000 in fifteen seconds, and not 200/s.
        let group = [one(0, 2, 0, 10.0, 1000), one(0, 2, 5, 10.0, 1000)];
        let all: Vec<&RunRecord> = group.iter().collect();
        let speed = *together(&all).measured().unwrap();
        assert!((speed - 2000.0 / 15.0).abs() < 1e-9, "{speed}");
        // The hour between two groups is nobody's.
        let later = [one(1, 2, 3600, 5.0, 500), one(1, 2, 3600, 5.0, 500)];
        let both: Vec<&RunRecord> = group.iter().chain(&later).collect();
        let speed = *together(&both).measured().unwrap();
        assert!((speed - 3000.0 / 20.0).abs() < 1e-9, "{speed}");
    }

    #[test]
    fn a_group_that_nobody_knows_whole_is_left_out_and_said() {
        let mut lost = [one(0, 2, 0, 10.0, 1000), one(0, 2, 0, 10.0, 1000)];
        lost[1].outcome = Outcome::Failed { why: "no".into() };
        lost[1].tvc_ms = None;
        let all: Vec<&RunRecord> = lost.iter().collect();
        assert!(together(&all).value().is_none());
        assert!(together(&all[..1]).value().is_none(), "the other one of the two is not here");
        let whole = [one(1, 2, 60, 10.0, 300), one(1, 2, 60, 10.0, 300)];
        let all: Vec<&RunRecord> = lost.iter().chain(&whole).collect();
        let Observed::Estimated { value, method } = together(&all) else { panic!("one group is missing") };
        assert!((value - 60.0).abs() < 1e-9 && method.contains("1 of 2 groups"), "{value} {method}");
    }

    #[test]
    fn a_p95_of_few_requests_says_how_many_there_are() {
        let few = Latency::of((1..=19).map(f64::from).collect(), (2, 2), false);
        assert_eq!((few.samples, few.far("request_ms")), (19, "19 of 20 requests".to_owned()));
        assert_eq!(few.p50, Observed::Known(10.0));
        let enough = Latency::of((0..=100).map(f64::from).collect(), (2, 3), false);
        assert_eq!((enough.p95.value(), enough.p95.is_known()), (Some(&95.0), false));
        assert_eq!(Latency::of(Vec::new(), (0, 3), false).far("request_ms"), say::UNKNOWN);
    }
}
