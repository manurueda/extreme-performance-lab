//! What the wait for the first event is made of: reading the prompt, the network at least, and the rest, where the
//! queue of the provider is.
//!
//! Nobody outside sees that queue, so nothing here is a measurement of it, and nothing here is a phase of one run. It is
//! a line through many requests ([`mod@lab_stats::waiting`]), with a floor for the network that `cc-net` measured.

use crate::doc::{Doc, Table};
use crate::{run, say};
use anyhow::{Context, Result, bail, ensure};
use lab_core::event::Source;
use lab_core::measure::Measure;
use lab_core::run::{Dataset, RunRecord};
use lab_core::{ExperimentId, Observed, jsonl};
use lab_stats::describe::median_interval;
use lab_stats::waiting::{Request, Waiting, waiting};
use lab_stats::{Bootstrap, Interval};
use lab_store::{Raw, Store, Which};
use lab_trace::Trace;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The least that the network takes: one round trip.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Floor {
    /// The server that was measured.
    pub host: String,
    /// Which probe of `cc-net` it was, and through what.
    pub probe: String,
    /// The median round trip, in milliseconds.
    pub rtt_ms: Interval,
}

/// The requests to one model, as one source timed them.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Model {
    /// The model.
    pub model: String,
    /// Who timed the first event.
    pub source: Source,
    /// The line.
    #[serde(flatten)]
    pub line: Waiting,
    /// How fast the model reads what the cache does not have, in tokens for each second.
    pub read_tps: Observed<Interval>,
    /// What reading was of the mean, in milliseconds.
    pub reading_ms: Observed<Interval>,
    /// What is left without the network, in milliseconds. The queue is in here, and is not all of it.
    pub rest_ms: Observed<Interval>,
}

/// The answer for all the models.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Waits {
    /// Where the requests come from.
    pub dataset: Dataset,
    /// What whoever reads the numbers has to know, if they are not real.
    pub warning: Option<&'static str>,
    /// Of what they are.
    pub of: String,
    /// The network, if somebody measured it.
    pub floor: Option<Floor>,
    /// Each model by itself, because each one reads at its own speed.
    pub models: Vec<Model>,
    /// Requests and runs that do not count, by why.
    pub left_out: BTreeMap<String, usize>,
    /// What else has to be known.
    pub notes: Vec<String>,
}

/// Reads what `cc-net probe path` or `cc-net probe tcp` printed, and takes the shortest median round trip to one server.
pub fn floor(file: &Path, host: Option<&str>, bootstrap: &Bootstrap) -> Result<Floor> {
    let (lines, _) = jsonl::read_all::<Measure>(file)?;
    let mut found = Vec::new();
    for line in &lines {
        let metric = match line.probe.as_str() {
            "net.path" => "rtt_ms",
            // Opening a connection takes one round trip too.
            "net.tcp" => "connect_ms",
            _ => continue,
        };
        let Some(server) = line.labels.get("host").filter(|server| host.is_none_or(|host| host == *server)) else {
            continue;
        };
        let samples = line.metrics.get(metric).map_or(&[][..], |series| &series.samples);
        let Some(rtt_ms) = median_interval(samples, None, bootstrap).filter(|rtt| rtt.low >= 0.0) else { continue };
        let network = line.labels.get("network").map_or(String::new(), |network| format!(", {network}"));
        found.push(Floor { host: server.clone(), probe: format!("{}{network}", line.probe), rtt_ms });
    }
    let hosts: BTreeSet<&str> = found.iter().map(|one| one.host.as_str()).collect();
    if hosts.len() > 1 {
        let hosts: Vec<_> = hosts.into_iter().collect();
        bail!("{} has several servers, so say which one with --host: {}", file.display(), hosts.join(", "));
    }
    let least = found.into_iter().min_by(|one, other| one.rtt_ms.estimate.total_cmp(&other.rtt_ms.estimate));
    least.with_context(|| {
        let whose = host.map_or(String::new(), |host| format!(" to {host}"));
        format!("{} has no round trips{whose}: `cc-net probe path SERVER > FILE` writes them", file.display())
    })
}

/// The runs that somebody means: each a run, an experiment or `EXP-0001/arm`. With nothing said, all of the dataset.
/// How a run ended does not matter here, because its requests waited the same.
fn chosen(store: &Store, said: &[String], dataset: Dataset) -> Result<(Dataset, Vec<RunRecord>)> {
    if said.is_empty() {
        return Ok((dataset, store.runs(&Which::of(dataset).valid())?));
    }
    let mut all = BTreeMap::new();
    for one in said {
        let runs = if one.starts_with("EXP-") {
            let (id, arm) = one.split_once('/').map_or((one.as_str(), None), |(id, arm)| (id, Some(arm)));
            let mut which = Which::of(dataset).experiment(ExperimentId::from(id)).valid();
            if let Some(arm) = arm {
                which = which.arm(arm);
            }
            let runs = store.runs(&which)?;
            ensure!(!runs.is_empty(), "no run of `{one}` counts, among the {dataset} ones");
            runs
        } else {
            vec![store.run(&run::find(store, one)?)?]
        };
        all.extend(runs.into_iter().map(|run| (run.run_id.clone(), run)));
    }
    let kinds: BTreeSet<String> = all.values().map(|run| run.dataset.to_string()).collect();
    ensure!(
        kinds.len() == 1,
        "these runs are {}, and those are never together",
        kinds.into_iter().collect::<Vec<_>>().join(" and ")
    );
    let runs: Vec<RunRecord> = all.into_values().collect();
    Ok((runs.first().map_or(dataset, |run| run.dataset), runs))
}

/// Works it out for each model.
pub fn waits(
    store: &Store,
    said: &[String],
    dataset: Dataset,
    floor: Option<Floor>,
    bootstrap: &Bootstrap,
) -> Result<Waits> {
    let (dataset, runs) = chosen(store, said, dataset)?;
    let mut left_out = BTreeMap::<String, usize>::new();
    let mut models = BTreeMap::<String, BTreeMap<Source, Vec<Request>>>::new();
    for (place, one) in runs.iter().enumerate() {
        if store.state(&one.run_id)?.0 != Raw::Here {
            *left_out.entry("runs without their events here".to_owned()).or_default() += 1;
            continue;
        }
        for request in Trace::of(&store.events(&one.run_id)?).timeline.requests {
            let usage = request.usage.filter(|usage| usage.all_input() > 0);
            let why = match (request.model, usage, request.ttft_ms) {
                _ if request.failed => "requests that failed",
                // The time to the first event can have the tries before it inside.
                _ if request.retries > 0 => "requests that were tried again",
                (None, ..) => "requests that do not say their model",
                (_, None, _) => "requests that do not say their tokens",
                (_, _, None) => "requests that do not say when their answer began",
                (Some(model), Some(usage), Some((first_ms, source))) => {
                    models.entry(model).or_default().entry(source).or_default().push(Request {
                        run: place,
                        uncached: usage.input.saturating_add(usage.cache_write) as f64,
                        cached: usage.cache_read as f64,
                        first_ms,
                    });
                    continue;
                }
            };
            *left_out.entry(why.to_owned()).or_default() += 1;
        }
    }
    let mut notes = Vec::new();
    let sites: BTreeSet<_> =
        runs.iter().map(|run| (&run.environment.site, &run.environment.network, &run.environment.isp)).collect();
    if sites.len() > 1 {
        notes.push(format!(
            "The runs are of {} places or networks, and the round trip was not the same in all of them",
            sites.len()
        ));
    }
    let mut all = Vec::new();
    for (model, sources) in models {
        // Each source has its own idea of when a request begins, so they are not put on one line.
        let most = sources.iter().max_by_key(|(source, requests)| (requests.len(), source.trust()));
        let Some((&source, requests)) = most else { continue };
        let others = sources.values().map(Vec::len).sum::<usize>() - requests.len();
        if others > 0 {
            *left_out.entry("requests that another source timed".to_owned()).or_default() += others;
        }
        let line = waiting(requests, bootstrap);
        let rest_ms = match &floor {
            Some(floor) => line.rest_ms(&floor.rtt_ms),
            None => Observed::unknown("nobody measured the network: --net FILE, with what `cc-net probe path` printed"),
        };
        all.push(Model { model, source, read_tps: line.read_tps(), reading_ms: line.reading_ms(), rest_ms, line });
    }
    let of = match said {
        [] => format!("all the runs that count, {}", runs.len()),
        some => format!("{} of {}", say::many(runs.len(), "run"), some.join(", ")),
    };
    Ok(Waits { dataset, warning: say::warning(dataset), of, floor, models: all, left_out, notes })
}

/// The two ends of an interval, for whoever has already said what is in the middle.
fn range(value: Option<&Interval>, show: impl Fn(f64) -> String) -> String {
    value.map_or_else(|| "unknown".to_owned(), |one| format!("{} to {}", show(one.low), show(one.high)))
}

impl Model {
    fn doc(&self, dataset: Dataset, floor: Option<&Floor>) -> Doc {
        let mut doc = Doc::new();
        let ms = |value: &Observed<Interval>| {
            let estimate =
                value.value().map_or_else(|| "unknown".to_owned(), |one| format!("~{}", say::time(one.estimate)));
            vec![estimate, range(value.value(), say::time)]
        };
        let mut table = Table::new(&["part of the mean wait", ">estimate", "interval"]);
        let mut row = |name: &str, cells: Vec<String>| table.row([vec![name.to_owned()], cells].concat());
        row("reading what the cache does not have", ms(&self.reading_ms));
        row("all that does not depend on the size", ms(&self.line.fixed_ms));
        if let Some(floor) = floor {
            let rtt = Some(&floor.rtt_ms);
            row("- of it, one round trip at least", vec![say::time(floor.rtt_ms.estimate), range(rtt, say::time)]);
            row("- of it, the queue and whatever else", ms(&self.rest_ms));
        }
        doc.table(&say::heading(dataset, &format!("{}: an estimate", self.model)), table);
        let line = &self.line;
        let mut all = Vec::new();
        let [small, large] = line.uncached.unwrap_or_default().map(|n| say::count(n.round()));
        all.push(format!(
            "{} of {}, that waited {} in the mean, as measured by `{}`. Most have between {small} and {large} tokens that \
             the cache does not have",
            say::many(line.requests, "request"),
            say::many(line.runs, "run"),
            say::number("ttft_ms", line.mean_ms.unwrap_or(f64::NAN)),
            self.source_word(),
        ));
        if let Observed::Estimated { value, method } = &self.read_tps {
            let tokens = |n: f64| format!("{} tokens/s", say::count(n));
            all.push(format!("It reads ~{} ({})", tokens(value.estimate), range(Some(value), tokens)));
            all.push(format!("How: {method}. {:.0}% sure", value.confidence * 100.0));
        }
        if let Some(explained) = line.explained {
            all.push(format!("The size explains {} of the differences between requests", say::percent(explained)));
        }
        all.extend(line.reasons.iter().map(|why| format!("NOT VALID: {why}")));
        if let (Some(_), true, Observed::Unknown(why)) = (floor, line.reasons.is_empty(), &self.rest_ms) {
            all.push(format!("No rest: {why}"));
        }
        all.extend(line.notes.iter().cloned());
        doc.list(all);
        doc
    }

    /// The name of the source as the events write it.
    fn source_word(&self) -> String {
        serde_json::to_value(self.source).ok().and_then(|word| word.as_str().map(str::to_owned)).unwrap_or_default()
    }
}

impl Waits {
    /// Whether some model has a valid estimate.
    pub fn valid(&self) -> bool {
        self.models.iter().any(|model| model.line.reasons.is_empty())
    }

    /// For people.
    pub fn doc(&self) -> Doc {
        let mut doc = Doc::new();
        doc.title(say::heading(self.dataset, "What the wait for the first event is made of"));
        if let Some(warning) = self.warning {
            doc.warning(warning);
        }
        doc.text(format!("Of {}. An estimate from many requests, and not a phase of any run.", self.of));
        if self.models.is_empty() {
            doc.text("No request says its model, its tokens and when its answer began.");
        }
        for model in &self.models {
            doc.append(model.doc(self.dataset, self.floor.as_ref()));
        }
        let mut all: Vec<String> =
            self.left_out.iter().map(|(why, count)| format!("Left out: {count} {why}")).collect();
        all.extend(self.notes.iter().cloned());
        match &self.floor {
            Some(floor) => all.push(format!(
                "The network is the shortest median round trip to {} ({}). It ends at the door of the provider, and what \
                 is behind that door is in the rest",
                floor.host, floor.probe
            )),
            None => all.push(
                "Nobody measured the network, so it is not apart: `cc-net probe path SERVER > FILE`, and then --net FILE"
                    .to_owned(),
            ),
        }
        all.push(
            "Nobody outside sees the queue of the provider. It is somewhere in what does not depend on the size, with \
             the network, the start of the answer, and reading from the cache"
                .to_owned(),
        );
        doc.list(all);
        doc
    }
}
