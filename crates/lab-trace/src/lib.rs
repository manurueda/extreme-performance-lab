//! From the events of one run to what they mean: a timeline, the agents, the critical path and the numbers of
//! `docs/metrics.md`. It only does arithmetic, and reads and writes nothing.
//!
//! Several sources can see the same request. [`Trace::of`] makes one piece of it, takes each time from the source that
//! we believe most about times ([`lab_core::event::Source::trust`]), and counts it once.
//!
//! ```
//! use lab_core::clock::{Clock, ManualClock};
//! use lab_core::event::{Body, Event, Source};
//! use lab_core::run::Outcome;
//! use std::time::Duration;
//!
//! let clock = ManualClock::new();
//! let prompt = Event::new(clock.now(), Source::Harness, Body::PromptSent);
//! clock.advance(Duration::from_secs(3));
//! let finish = Event::new(clock.now(), Source::Harness, Body::RunFinished { outcome: Outcome::Accepted });
//!
//! let trace = lab_trace::Trace::of(&[prompt, finish]);
//! assert_eq!(trace.metrics["tvc_ms"].measured(), Some(&3000.0));
//! // Nobody saw what Claude Code did, so that is no zero.
//! assert_eq!(trace.metrics["requests"].value(), None);
//! ```

mod agents;
mod gather;
mod join;
mod math;
mod metrics;
mod path;
mod programs;
mod service;
mod thing;
mod timeline;
mod tokens;
mod view;

pub use agents::{Agent, Runs};
pub use math::{Span, at_once, covered, union, without};
pub use path::{Path, Segment};
pub use programs::{Program, ProgramKind};
pub use service::{CacheLoss, Service};
pub use timeline::{Edge, Kind, Phase, Piece, Request, Timeline, Who};
pub use tokens::Totals;
pub use view::{Block, HostPoint, Lane, Series, Step, View};

use gather::Gathered;
use lab_core::{Event, Observed};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What the events of one run mean.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Trace {
    /// What happened, as pieces with a beginning and an end.
    pub timeline: Timeline,
    /// What the end of the run was waiting for, at each instant.
    pub path: Path,
    /// The agents. The main one is the first.
    pub agents: Vec<Agent>,
    /// Failures, retries, summaries and the cache.
    pub service: Service,
    /// Tokens and money, counted once.
    pub totals: Totals,
    /// What each program used, Claude Code and all that it started. Who used most of the processor is the first. Empty if
    /// nobody said it.
    #[serde(default)]
    pub programs: Vec<Program>,
    /// The numbers of `docs/metrics.md` that come from events, by their names there. What only several runs together can
    /// say is not here.
    pub metrics: BTreeMap<String, Observed<f64>>,
    /// What changes over time.
    pub series: Series,
    /// What whoever reads this should know, such as events that nobody understood.
    pub notes: Vec<String>,
}

impl Trace {
    /// Works out everything. The events are of one run, from any sources and in any order.
    pub fn of(events: &[Event]) -> Self {
        let mut line: Vec<&Event> = events.iter().collect();
        // The order in the file says nothing, so two events of the same moment go by what they say.
        let text = |event: &Event| serde_json::to_string(event).unwrap_or_default();
        line.sort_by(|a, b| {
            let key = |e: &Event| (e.at.mono_ns, e.source);
            key(a).cmp(&key(b)).then_with(|| text(a).cmp(&text(b)))
        });
        let mut all = Gathered::read(&line);
        let built = timeline::build(&mut all);
        let lanes = path::Lanes::new(&built.timeline);
        let path = path::critical(&built.timeline, &lanes, built.end_said);
        let agents = agents::all(&built, &lanes);
        let told = metrics::requests_told(&all, &built, &agents);
        let service = service::of(&built.timeline, &told, agents::would_be_seen(&all));
        let totals = tokens::totals(&all, &built.timeline);
        let flow = tokens::flow(&built.timeline);
        let programs = programs::of(&all);
        let metrics = metrics::of(&metrics::Parts {
            all: &all,
            built: &built,
            path: &path,
            agents: &agents,
            service: &service,
            totals: &totals,
            flow: &flow,
            programs: programs.as_ref(),
        });
        let series = view::series(&all, &built.timeline, &flow);
        let notes = notes(&all, &built.timeline, &totals);
        let programs = programs.map(|found| found.all).unwrap_or_default();
        Self { timeline: built.timeline, path, agents, service, totals, programs, metrics, series, notes }
    }

    /// What a dashboard draws, with at most this many pieces. If there are more, the shortest ones are left out.
    pub fn view(&self, most: usize) -> View {
        view::view(&self.timeline, &self.path, &self.agents, &self.series, most)
    }
}

fn notes(all: &Gathered, timeline: &Timeline, totals: &Totals) -> Vec<String> {
    let mut notes = Vec::new();
    if all.unread > 0 {
        notes.push(format!("{} events are of a kind that this version does not know", all.unread));
    }
    if all.runs.len() > 1 {
        notes.push(format!("the events are of {} runs, and they were read as one", all.runs.len()));
    }
    let open = timeline.pieces.iter().filter(|p| p.end_is == Edge::Open).count();
    if open > 0 {
        notes.push(format!("nobody saw {open} pieces end, so they go on until the end"));
    }
    let joined =
        timeline.pieces.iter().filter(|p| p.joined.is_some() && !matches!(p.kind, Kind::Waiting | Kind::Backoff));
    let joined = joined.count();
    if joined > 0 {
        notes.push(format!("{joined} pieces were put together without a name in common, and each one says how"));
    }
    let written = || totals.said.values().map(|u| u.output);
    if let (Some(least), Some(most)) = (written().min(), written().max())
        && most - least > most / 50
    {
        let said: Vec<String> = totals.said.iter().map(|(who, u)| format!("{who} {}", u.output)).collect();
        notes.push(format!("they do not agree on the tokens written: {}", said.join(", ")));
    }
    notes
}
