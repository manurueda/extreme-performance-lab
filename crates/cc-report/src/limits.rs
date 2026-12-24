//! What is worth trying: the most that a whole task could gain if one part of it took no time, and with how many agents
//! at once an account has no more to give.
//!
//! Both are models over what was measured, and no measurement. They say where not to look: a part of 2% cannot give more
//! than 2%, however good the idea is.

use crate::doc::{Doc, Table};
use crate::run::{self, Phases};
use crate::say;
use anyhow::{Context, Result, bail, ensure};
use lab_core::ExperimentId;
use lab_core::run::{Dataset, RunRecord};
use lab_stats::model::{self, Binds, Call, Capacity, Limits, Service, Speedup};
use lab_stats::{TaskKey, compare};
use lab_store::{Store, Which};
use lab_trace::Phase;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// The parts that are of the model and of the way to it. The rest is what we can work on without it.
const INFERENCE: [Phase; 2] = [Phase::Generation, Phase::Waiting];

/// The runs that somebody means.
struct Chosen {
    dataset: Dataset,
    of: String,
    runs: Vec<RunRecord>,
}

/// One run, or the accepted ones of an arm: `EXP-0001/A`, or `EXP-0001` for its baseline.
fn chosen(store: &Store, said: &str, dataset: Dataset) -> Result<Chosen> {
    let (id, arm) = said.split_once('/').map_or((said, None), |(id, arm)| (id, Some(arm)));
    if !id.starts_with("EXP-") {
        let run = store.run(&run::find(store, said)?)?;
        return Ok(Chosen { dataset: run.dataset, of: format!("the run {}", run.run_id), runs: vec![run] });
    }
    let id = ExperimentId::from(id);
    let arm = match arm {
        Some(arm) => arm.to_owned(),
        None => {
            let experiment = crate::experiment::definition(store, &id)?
                .with_context(|| format!("`{id}` is not in the lab, so say which arm: {id}/ARM"))?;
            let arms = lab_stats::design::arms(&experiment)?;
            let first = arms.into_iter().find(|one| one.arm.role == lab_core::experiment::Role::Baseline);
            first.map(|one| one.arm.name).with_context(|| format!("{id} has no baseline: say which arm"))?
        }
    };
    let mut runs = store.runs(&Which::of(dataset).experiment(id.clone()).arm(arm.as_str()).valid())?;
    runs.retain(|run| run.outcome.accepted());
    ensure!(!runs.is_empty(), "no accepted run of `{arm}` of {id} counts, among the {} ones", word(dataset));
    let of = format!("{} of the arm `{arm}` of {id}", say::many(runs.len(), "accepted run"));
    Ok(Chosen { dataset, of, runs })
}

fn word(dataset: Dataset) -> &'static str {
    match dataset {
        Dataset::Real => "real",
        Dataset::Simulated => "simulated",
        Dataset::Demo => "invented",
    }
}

/// One part of the critical path, and what it could give.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Part {
    /// Its name in `docs/metrics.md`.
    pub phase: String,
    /// How much of the whole it is, from 0 to 1.
    pub share: f64,
    /// The smallest and the largest share in one run.
    pub between: [f64; 2],
    /// How many times faster the whole would be if this went twice as fast.
    pub twice: f64,
    /// The same, ten times as fast.
    pub ten_times: f64,
    /// The most, if it took no time. Nothing if there is nothing else.
    pub limit: Option<f64>,
}

/// What each part of a task could give.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Gains {
    /// Where the runs come from.
    pub dataset: Dataset,
    /// What whoever reads the numbers has to know, if they are not real.
    pub warning: Option<&'static str>,
    /// Of what it is.
    pub of: String,
    /// The parts, from the largest to the smallest.
    pub parts: Vec<Part>,
    /// How much of the whole the model has, with the way to it.
    pub inference: f64,
    /// If everything else took no time, and so much of the inference went away.
    pub without_the_rest: Option<f64>,
    /// How much of the inference is not needed, as somebody said.
    pub redundant: f64,
    /// What somebody asked: those parts, so many times faster, all at once.
    pub asked: Option<Asked>,
    /// Runs that do not say where their time went.
    pub silent: usize,
}

/// Several parts at once.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Asked {
    /// Which ones, and how many times faster.
    pub faster: BTreeMap<String, f64>,
    /// What comes out.
    pub speedup: Speedup,
}

/// The name of a phase as people say it, `build`, or whole.
fn phase(said: &str, there: &BTreeMap<String, Vec<f64>>) -> Result<String> {
    let name = if said.starts_with("phase_") { said.to_owned() } else { format!("phase_{said}_ms") };
    if there.contains_key(&name) || Phase::ALL.iter().any(|one| one.metric() == name) {
        return Ok(name);
    }
    let all: Vec<&str> = Phase::ALL.iter().map(|one| Phases::word(one.metric())).collect();
    bail!("`{said}` is no phase. They are {}", all.join(", "))
}

/// Works it out. `faster` is what somebody thinks of doing, and `redundant` how much of the inference could go away.
pub fn gains(store: &Store, said: &str, dataset: Dataset, faster: &[(String, f64)], redundant: f64) -> Result<Gains> {
    let Chosen { dataset, of, runs } = chosen(store, said, dataset)?;
    // In each task, the mean of its runs. Then every task counts the same.
    let mut tasks = BTreeMap::<TaskKey, Vec<BTreeMap<String, f64>>>::new();
    let mut silent = 0;
    for one in &runs {
        let phases = match Phases::of_record(one) {
            Some(phases) => Some(phases),
            // The record may not have them, and its events may.
            None => run::report(store, &one.run_id, 1)?.phases,
        };
        match phases.filter(|phases| phases.total_ms > 0.0) {
            Some(found) => {
                let shares = found.parts.iter().map(|(name, time)| (name.clone(), time / found.total_ms));
                tasks.entry(TaskKey::of(one)).or_default().push(shares.collect());
            }
            None => silent += 1,
        }
    }
    ensure!(!tasks.is_empty(), "nobody knows where the time of {of} went");
    let names: BTreeSet<&String> = tasks.values().flatten().flat_map(BTreeMap::keys).collect();
    let mut shares = BTreeMap::<String, Vec<f64>>::new();
    let mut parts = Vec::new();
    for name in names {
        let of_run = |one: &BTreeMap<String, f64>| one.get(name).copied().unwrap_or(0.0);
        let all: Vec<f64> = tasks.values().flatten().map(of_run).collect();
        let each: Vec<f64> = tasks
            .values()
            .map(|runs| lab_stats::describe::mean(&runs.iter().map(of_run).collect::<Vec<_>>()))
            .collect();
        // Adding up can leave a hair more than the whole.
        let share = lab_stats::describe::mean(&each).clamp(0.0, 1.0);
        let limit = model::amdahl(share, 1.0)?.limit;
        parts.push(Part {
            phase: name.clone(),
            share,
            between: [all.iter().copied().fold(1.0, f64::min), all.iter().copied().fold(0.0, f64::max)],
            twice: model::amdahl(share, 2.0)?.whole,
            ten_times: model::amdahl(share, 10.0)?.whole,
            limit: limit.is_finite().then_some(limit),
        });
        shares.insert(name.clone(), all);
    }
    parts.sort_by(|one, other| other.share.total_cmp(&one.share).then_with(|| one.phase.cmp(&other.phase)));
    let share = |name: &str| parts.iter().find(|part| part.phase == name).map_or(0.0, |part| part.share);
    let inference = INFERENCE.iter().map(|phase| share(phase.metric())).sum::<f64>().clamp(0.0, 1.0);
    let most = model::amdahl_with_inference(inference, redundant, 1.0)?.limit;
    let asked = if faster.is_empty() {
        None
    } else {
        let mut all = BTreeMap::new();
        for (name, times) in faster {
            let name = phase(name, &shares)?;
            ensure!(all.insert(name.clone(), *times).is_none(), "`{}` is there twice", Phases::word(&name));
        }
        let each: Vec<(f64, f64)> = all.iter().map(|(name, times)| (share(name), *times)).collect();
        Some(Asked { speedup: model::amdahl_of(&each)?, faster: all })
    };
    Ok(Gains {
        dataset,
        warning: say::warning(dataset),
        of,
        parts,
        inference,
        without_the_rest: most.is_finite().then_some(most),
        redundant,
        asked,
        silent,
    })
}

/// How many times, or that there is no end to it.
fn limit(times: Option<f64>) -> String {
    times.map_or_else(|| "no limit".to_owned(), say::times)
}

impl Gains {
    /// For people.
    pub fn doc(&self) -> Doc {
        let mut doc = Doc::new();
        doc.title(say::heading(self.dataset, "The most that each part could give"));
        if let Some(warning) = self.warning {
            doc.warning(warning);
        }
        doc.text(format!("Of {}, along the critical path.", self.of));
        let mut table =
            Table::new(&["phase", ">of the whole", "in one run", ">twice as fast", ">10 times", ">if it took no time"]);
        for part in &self.parts {
            table.row(vec![
                Phases::word(&part.phase).to_owned(),
                say::percent(part.share),
                format!("{} to {}", say::percent(part.between[0]), say::percent(part.between[1])),
                say::times(part.twice),
                say::times(part.ten_times),
                limit(part.limit),
            ]);
        }
        doc.table(&say::heading(self.dataset, "How many times faster the whole task would be"), table);
        let less = if self.redundant > 0.0 {
            format!(" and {} of its time went away", say::percent(self.redundant))
        } else {
            String::new()
        };
        let mut all = vec![format!(
            "The model, with the way to it, is {} of the whole. If everything else took no time{less}, the whole would be \
             {} as fast.",
            say::percent(self.inference),
            limit(self.without_the_rest)
        )];
        if let Some(asked) = &self.asked {
            let each: Vec<String> =
                asked.faster.iter().map(|(name, times)| format!("{} {times}x", Phases::word(name))).collect();
            all.push(format!(
                "With {} as fast, the whole would be {}, and at most {}.",
                each.join(", "),
                say::times(asked.speedup.whole),
                limit(Some(asked.speedup.limit).filter(|limit| limit.is_finite()))
            ));
        }
        if self.silent > 0 {
            all.push(format!("{} of these runs do not say where their time went.", self.silent));
        }
        all.push(
            "It is arithmetic and no measurement (Amdahl). When a part gets shorter, something that ran next to it can \
             take its place on the critical path, so what comes out is less than this and never more."
                .to_owned(),
        );
        doc.list(all);
        doc
    }
}

/// What somebody says of a call and of the service. What is not said comes from the runs.
#[derive(Debug, Clone, Default, PartialEq, clap::Args)]
pub struct Said {
    /// Tokens in front of the model that the cache does not have, in one call.
    #[arg(long, value_name = "TOKENS")]
    pub uncached: Option<f64>,
    /// Tokens that come from the cache, in one call.
    #[arg(long, value_name = "TOKENS")]
    pub cached: Option<f64>,
    /// Tokens that the model writes, in one call.
    #[arg(long, value_name = "TOKENS")]
    pub output: Option<f64>,
    /// What an agent does between one call and the next one, in milliseconds: tools, builds, queues.
    #[arg(long, value_name = "MS")]
    pub between_ms: Option<f64>,
    /// How long until the first event, in milliseconds.
    #[arg(long, value_name = "MS")]
    pub first_ms: Option<f64>,
    /// How fast the service reads what the cache does not have, in tokens for each second. Without it, that is inside of
    /// the time to the first event, where nobody can tell it apart.
    #[arg(long, value_name = "TPS")]
    pub prefill_tps: Option<f64>,
    /// How fast it writes, in tokens for each second.
    #[arg(long, value_name = "TPS")]
    pub decode_tps: Option<f64>,
    /// Requests in a minute that the account may make.
    #[arg(long)]
    pub rpm: Option<f64>,
    /// Input tokens in a minute.
    #[arg(long)]
    pub itpm: Option<f64>,
    /// Output tokens in a minute.
    #[arg(long)]
    pub otpm: Option<f64>,
    /// What comes from the cache counts as input for that limit. With most models it does not.
    #[arg(long)]
    pub cached_counts: bool,
}

/// What an account lets through, by how many agents work at once.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Room {
    /// Where the numbers of the call come from. Nothing if somebody said all of them.
    pub dataset: Option<Dataset>,
    /// What whoever reads the numbers has to know, if they are not real.
    pub warning: Option<&'static str>,
    /// Of what they are.
    pub of: Option<String>,
    /// One call of an agent.
    pub call: Call,
    /// How the service answers it.
    pub service: Service,
    /// What the account may do.
    pub limits: Limits,
    /// For each number of agents.
    pub levels: Vec<(u32, Capacity)>,
}

/// A mean call of these runs: what they used, divided by how many requests there were.
fn mean_call(runs: &[RunRecord], said: &mut Said) {
    let number = |run: &RunRecord, name: &str| compare::value(run, name).value().copied().filter(|one| one.is_finite());
    let known: Vec<(&RunRecord, f64)> =
        runs.iter().filter_map(|run| Some((run, number(run, "requests").filter(|n| *n > 0.0)?))).collect();
    let requests: f64 = known.iter().map(|(_, n)| n).sum();
    if requests > 0.0 {
        let each = |of: &dyn Fn(&RunRecord) -> Option<f64>| {
            let all: Option<f64> = known.iter().map(|(run, _)| of(run)).sum();
            all.map(|all| all / requests)
        };
        let usage = |pick: fn(&lab_core::event::Usage) -> u64| {
            each(&move |run: &RunRecord| run.usage.value().map(|usage| pick(usage) as f64))
        };
        said.uncached = said.uncached.or_else(|| usage(|usage| usage.input + usage.cache_write));
        said.cached = said.cached.or_else(|| usage(|usage| usage.cache_read));
        said.output = said.output.or_else(|| usage(|usage| usage.output));
    }
    let median = |name: &str| lab_stats::median(&runs.iter().filter_map(|run| number(run, name)).collect::<Vec<_>>());
    said.first_ms = said.first_ms.or_else(|| median("ttft_ms_p50"));
    said.decode_tps = said.decode_tps.or_else(|| median("tps_active"));
    // With subagents, what one does between two calls is not what is left of the whole.
    let alone: Vec<&(&RunRecord, f64)> = known.iter().filter(|(run, _)| number(run, "agents") == Some(0.0)).collect();
    if said.between_ms.is_none() && alone.len() == runs.len() {
        let inference = |run: &RunRecord| Some(number(run, "phase_generation_ms")? + number(run, "phase_waiting_ms")?);
        let rest = alone.iter().map(|(run, _)| Some((run.first_delivery_ms? - inference(run)?).max(0.0)));
        said.between_ms = rest.sum::<Option<f64>>().map(|all| all / requests);
    }
}

/// Works it out for each number of agents, from what somebody says and, for the rest, from the runs that they mean.
pub fn room(store: Option<(&Store, &str, Dataset)>, mut said: Said, agents: &[u32]) -> Result<Room> {
    let from = store.map(|(store, one, dataset)| chosen(store, one, dataset)).transpose()?;
    if let Some(from) = &from {
        mean_call(&from.runs, &mut said);
    }
    let need = |value: Option<f64>, name: &str, what: &str| {
        value.with_context(|| format!("nobody knows {what}: say it with --{name}"))
    };
    let call = Call {
        uncached_tokens: need(said.uncached, "uncached", "how many tokens in front of the model are not in the cache")?,
        cached_tokens: said.cached.unwrap_or(0.0),
        output_tokens: need(said.output, "output", "how many tokens a call writes")?,
        tools_ms: need(said.between_ms, "between-ms", "what an agent does between two calls")?,
        queue_ms: 0.0,
    };
    let service = Service {
        // So fast that it is nothing: it is already in the time to the first event.
        prefill_tps: said.prefill_tps.unwrap_or(1e15),
        cached_tps: None,
        decode_tps: need(said.decode_tps, "decode-tps", "how fast the model writes")?,
        latency_ms: need(said.first_ms, "first-ms", "how long the first event takes")?,
    };
    let limits = Limits { rpm: said.rpm, itpm: said.itpm, otpm: said.otpm, cached_counts: said.cached_counts };
    let levels = agents.iter().map(|&n| Ok((n, model::capacity(&call, &service, &limits, f64::from(n))?)));
    let levels = levels.collect::<Result<Vec<_>, lab_stats::Error>>()?;
    Ok(Room {
        dataset: from.as_ref().map(|from| from.dataset),
        warning: from.as_ref().and_then(|from| say::warning(from.dataset)),
        of: from.map(|from| from.of),
        call,
        service,
        limits,
        levels,
    })
}

impl Room {
    /// For people.
    pub fn doc(&self) -> Doc {
        let heading = |text: &str| self.dataset.map_or_else(|| text.to_owned(), |one| say::heading(one, text));
        let mut doc = Doc::new();
        doc.title(heading("What an account lets through"));
        if let Some(warning) = self.warning {
            doc.warning(warning);
        }
        let (call, tokens) = (&self.call, |n: f64| say::count(n.round()));
        let mut all = Vec::new();
        all.extend(self.of.as_ref().map(|of| format!("What nobody said is the mean of {of}.")));
        all.push(format!(
            "One call: {} tokens that the cache does not have, {} that it has, {} written, and {} until the next one.",
            tokens(call.uncached_tokens),
            tokens(call.cached_tokens),
            tokens(call.output_tokens),
            say::time(call.tools_ms)
        ));
        doc.list(all);
        let mut table =
            Table::new(&[">agents", ">one call", ">calls/min", ">tokens/s, all", "what does not let more through"]);
        for (agents, found) in &self.levels {
            let binds = match found.binds {
                Binds::Agents => "nothing: more agents would do more",
                Binds::Rpm => "requests in a minute",
                Binds::Itpm => "input tokens in a minute",
                Binds::Otpm => "output tokens in a minute",
            };
            table.row(vec![
                agents.to_string(),
                say::time(found.call_ms),
                say::count(found.calls_per_minute),
                say::count(found.output_tps),
                binds.to_owned(),
            ]);
        }
        doc.table(&heading("By how many agents work at once"), table);
        let at = self.levels.first().and_then(|(_, found)| found.agents_at_limit);
        doc.list(vec![
            match at {
                Some(at) => format!("The limit is reached with about {} agents. More of them only wait.", say::count(at)),
                None => "Nobody said a limit of the account, so nothing here stops: --rpm, --itpm, --otpm.".to_owned(),
            },
            "It is a model: all the agents make the same calls without a pause, and the service is as fast with many as \
             with one. How many agents there are is for Claude to decide."
                .to_owned(),
        ]);
        doc
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::Observed;
    use lab_core::run::example;

    #[test]
    fn a_mean_call_is_all_that_was_used_by_how_many_requests() {
        let mut run = example("A", 100_000.0);
        run.usage =
            Observed::Known(lab_core::event::Usage { input: 300, output: 500, cache_read: 9000, cache_write: 700 });
        run.first_delivery_ms = Some(90_000.0);
        for (name, value) in [
            ("requests", 10.0),
            ("agents", 0.0),
            ("ttft_ms_p50", 800.0),
            ("tps_active", 50.0),
            ("phase_generation_ms", 40_000.0),
            ("phase_waiting_ms", 10_000.0),
        ] {
            run.metrics.insert(name.into(), Observed::Known(value));
        }
        let mut said = Said { output: Some(99.0), ..Said::default() };
        mean_call(std::slice::from_ref(&run), &mut said);
        assert_eq!((said.uncached, said.cached, said.output), (Some(100.0), Some(900.0), Some(99.0)));
        assert_eq!((said.first_ms, said.decode_tps, said.between_ms), (Some(800.0), Some(50.0), Some(4000.0)));
        // With subagents nobody knows what each one did between two calls.
        run.metrics.insert("agents".into(), Observed::Known(3.0));
        let mut said = Said::default();
        mean_call(&[run], &mut said);
        assert_eq!(said.between_ms, None);
        assert!(room(None, said, &[1]).unwrap_err().to_string().contains("--between-ms"));
    }

    #[test]
    fn the_tightest_limit_is_the_one_that_is_said() {
        let said = Said {
            uncached: Some(2000.0),
            output: Some(500.0),
            between_ms: Some(4000.0),
            first_ms: Some(1000.0),
            decode_tps: Some(100.0),
            otpm: Some(80_000.0),
            ..Said::default()
        };
        let found = room(None, said, &[1, 64]).unwrap();
        // A call is 1 s and 500 / 100 s, and an agent makes 6 in a minute. The limit lets 160 through.
        assert!((found.levels[0].1.calls_per_minute - 6.0).abs() < 1e-6);
        assert!((found.levels[1].1.calls_per_minute - 160.0).abs() < 1e-6);
        let text = found.doc().write(crate::Style::Terminal);
        assert!(text.contains("output tokens in a minute") && text.contains("about 26.7 agents"), "{text}");
    }
}
