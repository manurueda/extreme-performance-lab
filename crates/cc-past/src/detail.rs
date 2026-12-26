//! A session from inside: round by round, agent by agent and tool by tool, how many worked at once, and who the end
//! waited for.

use crate::money::{Cost, Prices, Spent, Tokens};
use crate::path::{Call, Lane, path};
use crate::session::{Agent, MAIN, Session};
use crate::summary::Summary;
use crate::track::Launch;
use crate::when::Moment;
use lab_trace::{Span, covered};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

/// An answer that takes longer than this is not one that comes at once, in milliseconds.
const AT_ONCE: u64 = 10_000;

/// All that there is to say of a session. The names are those of `--json`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Detail {
    /// The whole of it.
    #[serde(flatten)]
    pub summary: Summary,
    /// From each message of the person until the next one.
    pub by_round: Vec<Round>,
    /// The main one first, and then as they began.
    pub by_agent: Vec<Doer>,
    /// The one that took longest first.
    pub by_tool: Vec<ToolTime>,
    /// How many worked at once.
    pub at_once: AtOnce,
    /// Who the end waited for: the time that the session worked, shared out among its agents.
    pub path: Vec<Step>,
}

/// From a message of the person until the next one, or until the end.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Round {
    /// Its number, from 1.
    pub n: usize,
    /// When the person wrote.
    pub started: Moment,
    /// When the person wrote again, or the end of the session.
    pub ended: Moment,
    /// For how long at least one agent worked.
    pub working_ms: u64,
    /// Requests to the model, of all the agents.
    pub requests: u64,
    /// What they cost.
    #[serde(flatten)]
    pub cost: Cost,
}

/// An agent.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Doer {
    /// `main`, or its name in the files.
    pub agent: String,
    /// What it was launched for. Nothing for the main one, and if nobody says it.
    pub name: Option<String>,
    /// What kind of agent it is.
    #[serde(rename = "type")]
    pub kind: Option<String>,
    /// Who launched it. Nothing for the main one, and if nobody says it.
    pub parent: Option<String>,
    /// How much it was asked to think, at the end.
    pub effort: Option<String>,
    /// The models that it asked.
    pub models: Vec<String>,
    /// When its first stretch began.
    pub started: Option<Moment>,
    /// When its last stretch ended.
    pub ended: Option<Moment>,
    /// How many times it worked after a message.
    pub stretches: usize,
    /// For how long.
    pub working_ms: u64,
    /// Its requests to the model.
    pub requests: u64,
    /// Their tokens.
    pub tokens: Tokens,
    /// What they cost.
    #[serde(flatten)]
    pub cost: Cost,
    /// How many times it used a tool.
    pub tools: usize,
    /// Those of its requests that came before any message, so nobody knows how long they took.
    pub untimed_requests: u64,
    /// For how long the end waited for it.
    pub path_ms: u64,
    /// When it worked, for whoever draws it.
    #[serde(skip)]
    pub spans: Vec<Span>,
}

/// What a tool took.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ToolTime {
    /// Its name.
    pub tool: String,
    /// How many times somebody used it.
    pub calls: usize,
    /// How many of those answered with a mistake.
    pub failed: usize,
    /// How many have no answer. They have no time.
    pub unfinished: usize,
    /// The time of each call, added up. Those that went on at once count each one.
    pub total_ms: u64,
    /// For how long at least one of them went on.
    pub busy_ms: u64,
    /// The time of the longest one.
    pub longest_ms: u64,
}

/// How many agents worked at once.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AtOnce {
    /// The most that there were.
    pub most: usize,
    /// For how long there were exactly so many. It adds up to `elapsed_ms`.
    pub ms: BTreeMap<usize, u64>,
}

/// A piece of the time that the session worked, and whose it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Step {
    /// `main`, or the name of the agent.
    pub agent: String,
    /// When it begins.
    pub started: Moment,
    /// How long it is.
    pub ms: u64,
}

impl Detail {
    /// Of this session, with these prices.
    pub fn of(session: &Session, prices: &Prices) -> Self {
        let pieces = path(&lanes(session));
        let mut waited = vec![0; session.agents.len()];
        for piece in &pieces {
            waited[piece.agent] += piece.span.1 - piece.span.0;
        }
        let step = |piece: &crate::path::Piece| Step {
            agent: session.agents[piece.agent].id.clone(),
            started: Moment(piece.span.0),
            ms: piece.span.1 - piece.span.0,
        };
        Self {
            summary: Summary::of(session, prices),
            by_round: rounds(session, prices),
            by_agent: session.agents.iter().zip(waited).map(|(agent, waited)| doer(agent, waited, prices)).collect(),
            by_tool: tools(session),
            at_once: at_once(session),
            path: pieces.iter().map(step).collect(),
        }
    }
}

fn rounds(session: &Session, prices: &Prices) -> Vec<Round> {
    // In the order of the file and by the clock are the same, unless the clock went back.
    let written = &session.main().track.rounds;
    let mut order: Vec<usize> = (0..written.len()).collect();
    order.sort_by_key(|&place| written[place]);
    let begins: Vec<u64> = order.iter().map(|&place| written[place]).collect();
    let mut number = vec![0; order.len()];
    order.iter().enumerate().for_each(|(n, &place)| number[place] = n);
    let mut spent = vec![Spent::default(); begins.len()];
    for agent in &session.agents {
        for request in &agent.track.requests {
            // The main one answers what comes before in its file, and the others work at the same time as it.
            let round = if agent.id == MAIN {
                request.round.checked_sub(1).map(|place| number[place])
            } else {
                request.at.and_then(|at| begins.partition_point(|&begin| begin <= at).checked_sub(1))
            };
            if let Some(round) = round {
                spent[round].add(&agent.track.models[request.model], request.tokens);
            }
        }
    }
    let end = session.bounds.map_or(0, |bounds| bounds.1);
    let round = |(place, spent): (usize, Spent)| {
        let begin = begins[place];
        let end = begins.get(place + 1).copied().unwrap_or(end.max(begin));
        Round {
            n: place + 1,
            started: Moment(begin),
            ended: Moment(end),
            working_ms: within(&session.busy, (begin, end)),
            requests: spent.requests(),
            cost: prices.cost(&spent),
        }
    };
    spent.into_iter().enumerate().map(round).collect()
}

/// How much of this time is between those two moments.
fn within(spans: &[Span], (begin, end): Span) -> u64 {
    let first = spans.partition_point(|span| span.1 <= begin);
    let inside = spans[first..].iter().take_while(|span| span.0 < end);
    inside.map(|span| span.1.min(end) - span.0.max(begin)).sum()
}

fn doer(agent: &Agent, path_ms: u64, prices: &Prices) -> Doer {
    let spent = agent.spent();
    let bounds = agent.bounds();
    // A model of which all the requests are copies of those of another agent was not asked by this one.
    let asked = |place: &usize| agent.track.requests.iter().any(|request| request.model == *place);
    let models = (0..agent.track.models.len()).filter(asked);
    Doer {
        agent: agent.id.clone(),
        name: agent.name.clone(),
        kind: agent.kind.clone(),
        parent: agent.parent.clone(),
        effort: agent.effort.clone(),
        models: models.map(|place| agent.track.models[place].clone()).collect(),
        started: bounds.map(|bounds| Moment(bounds.0)),
        ended: bounds.map(|bounds| Moment(bounds.1)),
        stretches: agent.track.stretches,
        working_ms: covered(agent.track.spans.clone()),
        requests: spent.requests(),
        tokens: spent.tokens(),
        cost: prices.cost(&spent),
        tools: agent.calls(),
        untimed_requests: agent.untimed() as u64,
        path_ms,
        spans: agent.track.spans.clone(),
    }
}

fn tools(session: &Session) -> Vec<ToolTime> {
    let mut by: BTreeMap<&str, (ToolTime, Vec<Span>)> = BTreeMap::new();
    for (name, tool) in session.agents.iter().flat_map(|agent| &agent.track.tools) {
        let (all, spans) = by.entry(name).or_insert_with(|| {
            let none = ToolTime {
                tool: name.clone(),
                calls: 0,
                failed: 0,
                unfinished: 0,
                total_ms: 0,
                busy_ms: 0,
                longest_ms: 0,
            };
            (none, Vec::new())
        });
        all.calls += tool.calls;
        all.failed += tool.failed;
        all.unfinished += tool.unfinished;
        for (begin, end) in &tool.spans {
            all.total_ms += end - begin;
            all.longest_ms = all.longest_ms.max(end - begin);
        }
        spans.extend(&tool.spans);
    }
    let whole = |(tool, spans)| ToolTime { busy_ms: covered(spans), ..tool };
    let mut all: Vec<ToolTime> = by.into_values().map(whole).collect();
    all.sort_by(|a, b| b.total_ms.cmp(&a.total_ms).then_with(|| a.tool.cmp(&b.tool)));
    all
}

fn at_once(session: &Session) -> AtOnce {
    let Some((begin, end)) = session.bounds.filter(|_| session.worked()) else { return AtOnce::default() };
    let spans = session.agents.iter().flat_map(|agent| &agent.track.spans);
    // Whoever ends goes before whoever begins in the same moment.
    let mut edges: Vec<(u64, bool)> = spans.flat_map(|span| [(span.0, true), (span.1, false)]).collect();
    edges.sort_unstable();
    edges.push((end, false));
    let mut all = AtOnce::default();
    let (mut now, mut at) = (0_usize, begin);
    for (time, begins) in edges {
        if time > at {
            *all.ms.entry(now).or_default() += time - at;
            all.most = all.most.max(now);
            at = time;
        }
        now = if begins { now + 1 } else { now.saturating_sub(1) };
    }
    all
}

/// Who launched whom, when each one worked, and whom it waited for.
fn lanes(session: &Session) -> Vec<Lane> {
    let agents = || session.agents.iter().enumerate();
    let places: HashMap<&str, usize> = agents().map(|(place, agent)| (agent.id.as_str(), place)).collect();
    let mut calls: HashMap<&str, usize> =
        agents().filter_map(|(place, agent)| Some((agent.call.as_deref()?, place))).collect();
    let used: HashSet<&str> =
        agents().flat_map(|(_, agent)| &agent.track.launches).map(|launch| launch.call.as_str()).collect();
    calls.retain(|call, _| used.contains(call));
    // If no agent says that it was launched by a call, it can be any of those that do not say by which one they were.
    let known: HashSet<usize> = calls.values().copied().collect();
    let unknown: Vec<usize> = (1..session.agents.len()).filter(|place| !known.contains(place)).collect();
    let call = |launch: &Launch| {
        let agent = calls.get(launch.call.as_str()).copied();
        let ends = agent.and_then(|agent| session.agents[agent].track.spans.first()).map(|span| span.1);
        let span = (launch.begin, launch.end.unwrap_or(u64::MAX));
        let agents = agent.map_or_else(|| unknown.clone(), |agent| vec![agent]);
        (!behind(span, ends)).then_some(Call { span, agents })
    };
    let lane = |agent: &Agent| Lane {
        parent: agent.parent.as_deref().and_then(|parent| places.get(parent)).copied(),
        spans: agent.track.spans.clone(),
        idle: agent.track.held.clone(),
        calls: agent.track.launches.iter().filter_map(call).collect(),
    };
    session.agents.iter().map(lane).collect()
}

/// Whether an agent that ends then works behind whoever called it, from the call and its answer. The answer of those comes
/// at once, with most of the work still to do. One that somebody has put behind later was waited for until then, and one
/// that writes something a moment after its answer was waited for all the time.
fn behind((called, answered): Span, ends: Option<u64>) -> bool {
    let waited = answered.saturating_sub(called);
    waited < AT_ONCE && ends.is_some_and(|ends| ends.saturating_sub(answered) > waited)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_answers_at_once_and_goes_on_works_behind() {
        let second = 1000;
        assert!(behind((0, second), Some(40 * second)));
        // It has ended, it wrote something three milliseconds later, and somebody put it behind after two minutes.
        assert!(!behind((0, 60 * second), Some(59 * second)) && !behind((0, 8 * second), Some(8 * second + 3)));
        assert!(!behind((0, 120 * second), Some(400 * second)) && !behind((0, u64::MAX), Some(5)));
        assert!(!behind((0, second), None));
    }

    #[test]
    fn only_what_is_between_two_moments_counts() {
        let spans = [(0, 10), (20, 30), (40, 50)];
        assert_eq!(within(&spans, (5, 45)), 5 + 10 + 5);
        assert_eq!(within(&spans, (22, 24)), 2);
        assert_eq!((within(&spans, (10, 20)), within(&spans, (50, 60)), within(&spans, (30, 30))), (0, 0, 0));
    }
}
