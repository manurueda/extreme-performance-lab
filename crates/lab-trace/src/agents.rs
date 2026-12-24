//! The subagents: who launched whom, how long they lived, and what they did meanwhile.

use crate::gather::Gathered;
use crate::math::{Span, covered, ms, share_out, union, without};
use crate::path::Lanes;
use crate::timeline::{Built, Kind, Phase, Piece, Timeline, Who, busy};
use lab_core::Observed;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Where an agent runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Runs {
    /// Inside of the program of whoever launched it, as the native agents of Claude Code do.
    #[default]
    Native,
    /// In a program of its own, with a session of its own. The main agent always does.
    Process,
}

/// An agent of Claude Code. It is a conversation with the model, and hardly ever a process.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Agent {
    /// Which one.
    pub who: Who,
    /// What Claude Code calls this type of agent.
    pub agent_type: Option<String>,
    /// Who launched it. The main one has nobody.
    pub parent: Option<Who>,
    /// How many agents there are above it.
    pub depth: usize,
    /// Whether who launched it went on meanwhile, if somebody says so.
    pub background: Option<bool>,
    /// Whether it is a native agent or a process of its own.
    #[serde(default)]
    pub runs: Runs,
    /// Its piece in the timeline.
    pub piece: usize,
    /// From when until when it lived, on the monotonic clock.
    pub life_ns: (u64, u64),
    /// How long it lived.
    pub life_ms: Observed<f64>,
    /// From launching it to the first thing that it did.
    pub first_event_ms: Observed<f64>,
    /// How long the model wrote for it.
    pub generating_ms: Observed<f64>,
    /// How long it had a request without an answer yet, or waited before trying again.
    pub waiting_ms: Observed<f64>,
    /// How long it had some tool working, without those that launch other agents.
    pub tools_ms: Observed<f64>,
    /// How long it did nothing but wait for the agents that it launched.
    pub agents_wait_ms: Observed<f64>,
    /// Its life, with each instant in one phase. In milliseconds.
    pub phases_ms: BTreeMap<Phase, f64>,
    /// How many requests of it were seen.
    pub requests: usize,
    /// How many times it was seen calling a tool, also to launch another agent.
    pub tools: usize,
    /// The tokens that it wrote.
    pub output_tokens: Observed<f64>,
    /// Those tokens for each second in which it was generating.
    pub tps_active: Observed<f64>,
}

const NO_REQUESTS: &str = "no source tells of its requests to the model";

/// All the agents, the main one first and the others by when they began.
pub(crate) fn all(built: &Built, lanes: &Lanes) -> Vec<Agent> {
    let timeline = &built.timeline;
    let mut requests: BTreeMap<&Who, Vec<&crate::Request>> = BTreeMap::new();
    for request in &timeline.requests {
        requests.entry(&timeline.pieces[request.piece].who).or_default().push(request);
    }
    let mut tools: BTreeMap<&Who, Vec<&Piece>> = BTreeMap::new();
    for (_, tool) in timeline.of(Kind::Tool) {
        tools.entry(&tool.who).or_default().push(tool);
    }
    let mut children: BTreeMap<Who, Vec<&Piece>> = BTreeMap::new();
    for (_, agent) in timeline.of(Kind::Agent) {
        children.entry(parent(timeline, agent)).or_default().push(agent);
    }
    let lives = std::iter::once((0, &timeline.pieces[0])).chain(timeline.of(Kind::Agent));
    lives
        .map(|(place, piece)| {
            let who = &piece.who;
            let requests = requests.get(who).map(Vec::as_slice).unwrap_or_default();
            let tools = tools.get(who).map(Vec::as_slice).unwrap_or_default();
            let children = children.get(who).map(Vec::as_slice).unwrap_or_default();
            one(built, lanes, (place, piece), requests, tools, children)
        })
        .collect()
}

/// Who launched it: whoever used the tool, or the agent that it is inside of.
fn parent(timeline: &Timeline, agent: &Piece) -> Who {
    match agent.parent.map(|p| &timeline.pieces[p]) {
        Some(above) if above.who != agent.who => above.who.clone(),
        _ => Who::Main,
    }
}

fn depth(timeline: &Timeline, piece: &Piece) -> usize {
    let mut above = piece.parent;
    let mut depth = 0;
    while let Some(place) = above {
        depth += usize::from(matches!(timeline.pieces[place].kind, Kind::Agent | Kind::Run));
        above = timeline.pieces[place].parent;
    }
    depth
}

fn one(
    built: &Built,
    lanes: &Lanes,
    (place, piece): (usize, &Piece),
    requests: &[&crate::Request],
    tools: &[&Piece],
    children: &[&Piece],
) -> Agent {
    let timeline = &built.timeline;
    let who = &piece.who;
    let life = piece.span();
    let main = *who == Who::Main;
    let phases = phases(timeline, lanes, piece, !requests.is_empty());
    let times = |sure: bool, value: f64| {
        if sure { Observed::Known(value) } else { Observed::estimated(value, "some of the times are estimates") }
    };
    let of = |r: &crate::Request| &timeline.pieces[r.piece];

    let with_first: Vec<(Span, bool, &crate::Request)> = requests
        .iter()
        .filter_map(|r| {
            let piece = &timeline.pieces[r.piece];
            Some(((r.first_ns?.clamp(piece.begin_ns, piece.end_ns), piece.end_ns), piece.end_is.said(), *r))
        })
        .collect();
    let generating = covered(with_first.iter().map(|g| g.0).collect());
    let generating_ms = if requests.is_empty() {
        Observed::unknown(NO_REQUESTS)
    } else if with_first.len() < requests.iter().filter(|r| !r.failed).count() {
        let known = with_first.len();
        match known {
            0 => Observed::unknown("no source tells when its answers begin"),
            _ => Observed::estimated(
                ms(generating),
                format!("only {known} of {} requests say when their answer begins", requests.len()),
            ),
        }
    } else {
        times(with_first.iter().all(|g| g.1), ms(generating))
    };
    let waits = timeline.pieces.iter().filter(|p| p.who == *who && matches!(p.kind, Kind::Waiting | Kind::Backoff));
    let waiting_ms = if with_first.is_empty() {
        Observed::unknown(if requests.is_empty() { NO_REQUESTS } else { "no source tells when its answers begin" })
    } else {
        times(requests.iter().filter(|r| r.first_ns.is_some()).all(|r| of(r).begin_is.said()), {
            ms(covered(waits.map(Piece::span).collect()))
        })
    };
    let work: Vec<&&Piece> = tools.iter().filter(|t| !timeline.launches(t)).collect();
    let tools_ms = times(work.iter().all(|t| t.sure()), ms(covered(work.iter().map(|t| t.span()).collect())));

    let alive = union(children.iter().map(|c| c.span()).collect());
    let own = busy(timeline, who);
    let agents_wait_ms = if requests.is_empty() && !children.is_empty() {
        Observed::unknown(NO_REQUESTS)
    } else {
        let sure = children.iter().all(|c| c.sure()) && requests.iter().all(|r| of(r).sure());
        times(sure, ms(covered(without(&alive, &own))))
    };

    let written: u64 = requests.iter().filter(|r| r.output_counted).filter_map(|r| r.usage).map(|u| u.output).sum();
    let counted = requests.iter().filter(|r| r.output_counted).count();
    let output_tokens = if counted == 0 {
        Observed::unknown("no source counts what it wrote")
    } else if counted == requests.iter().filter(|r| !r.failed).count() {
        Observed::Known(written as f64)
    } else {
        Observed::estimated(written as f64, format!("only {counted} of {} requests were counted", requests.len()))
    };

    let first_event_ms = match who {
        Who::Agent(id) => match (built.launched.get(id), built.first_seen.get(id)) {
            (Some(&from), Some(&to)) => Observed::Known(ms(to.saturating_sub(from))),
            (None, _) => Observed::unknown("no source tells when it was launched"),
            (_, None) => Observed::unknown("no source saw it do anything"),
        },
        _ => Observed::unknown("nobody launches the main agent"),
    };
    Agent {
        who: who.clone(),
        agent_type: Some(piece.name.clone()).filter(|name| !main && !name.is_empty()),
        parent: (!main).then(|| parent(timeline, piece)),
        depth: depth(timeline, piece),
        background: match who {
            Who::Agent(id) => built.background.get(id).copied(),
            _ => None,
        },
        runs: match who {
            Who::Agent(id) if !built.apart.contains(id) => Runs::Native,
            _ => Runs::Process,
        },
        piece: place,
        life_ns: life,
        life_ms: how_long(piece),
        first_event_ms,
        generating_ms,
        waiting_ms,
        tools_ms,
        agents_wait_ms,
        phases_ms: phases,
        requests: requests.len(),
        tools: tools.len(),
        output_tokens,
        tps_active: speed(requests.iter().copied(), timeline),
    }
}

/// How long a piece lasted, and how we know.
fn how_long(piece: &Piece) -> Observed<f64> {
    use crate::timeline::Edge;
    let long = ms(piece.end_ns - piece.begin_ns);
    let how: Vec<String> = [("begins", &piece.begin_is), ("ends", &piece.end_is)]
        .into_iter()
        .filter_map(|(what, edge)| match edge {
            Edge::Said(_) => None,
            Edge::Estimated(how) => Some(format!("it {what} at {how}")),
            Edge::Open => Some("nobody saw it end".to_owned()),
        })
        .collect();
    if how.is_empty() { Observed::Known(long) } else { Observed::estimated(long, how.join(", and ")) }
}

/// Tokens for each second of generation, of the requests that say both. The seconds of two agents are two seconds.
pub(crate) fn speed<'a>(requests: impl Iterator<Item = &'a crate::Request>, timeline: &Timeline) -> Observed<f64> {
    let (mut tokens, mut time, mut left, mut used) = (0_u64, 0_u64, 0_usize, 0_usize);
    for request in requests.filter(|r| !r.failed) {
        let piece = &timeline.pieces[request.piece];
        match (request.usage, request.first_ns) {
            (Some(usage), Some(first)) if request.output_counted && piece.end_is.said() && first < piece.end_ns => {
                tokens += usage.output;
                time += piece.end_ns - first.max(piece.begin_ns);
                used += 1;
            }
            _ => left += 1,
        }
    }
    if time == 0 {
        return Observed::unknown("no request says both what it wrote and when its answer began and ended");
    }
    let speed = tokens as f64 / (time as f64 / 1e9);
    if left == 0 {
        Observed::Known(speed)
    } else {
        Observed::estimated(speed, format!("only {used} of {} requests say enough", used + left))
    }
}

/// The life of one agent, with each instant in one phase.
fn phases(timeline: &Timeline, lanes: &Lanes, piece: &Piece, thinks: bool) -> BTreeMap<Phase, f64> {
    let (from, to) = piece.span();
    let items: Vec<(Span, Phase)> =
        lanes.going_on(timeline, &piece.who, from, to).iter().map(|(_, p)| (p.span(), p.phase)).collect();
    let mut phases = BTreeMap::new();
    for ((begin, end), phase) in share_out(from, to, &items, if thinks { Phase::Runtime } else { Phase::Unknown }) {
        *phases.entry(phase).or_insert(0) += end - begin;
    }
    phases.into_iter().map(|(phase, time)| (phase, ms(time))).collect()
}

/// Uses of a tool with exactly the same input as an earlier one by another agent.
pub(crate) fn duplicates(built: &Built) -> Observed<f64> {
    let timeline = &built.timeline;
    let mut earlier: BTreeMap<(&str, &str), BTreeSet<&Who>> = BTreeMap::new();
    let (mut twice, mut all, mut unnamed) = (0_usize, 0_usize, 0_usize);
    for (place, tool) in timeline.of(Kind::Tool) {
        all += 1;
        let Some(input) = built.inputs.get(&place) else {
            unnamed += 1;
            continue;
        };
        let users = earlier.entry((tool.name.as_str(), input.as_str())).or_default();
        twice += usize::from(users.iter().any(|who| **who != tool.who));
        users.insert(&tool.who);
    }
    if all == 0 {
        Observed::unknown("no tools were seen")
    } else if unnamed == all {
        Observed::unknown("no source gives the fingerprint of what the tools were asked")
    } else if unnamed > 0 {
        Observed::estimated(twice as f64, format!("{unnamed} of {all} uses have no fingerprint"))
    } else {
        Observed::Known(twice as f64)
    }
}

/// Whether some source would have said it if there had been subagents.
pub(crate) fn would_be_seen(all: &Gathered) -> bool {
    use lab_core::event::Source;
    [Source::Cli, Source::Hook, Source::Otel, Source::Transcript].iter().any(|s| all.sources.contains(s))
}
