//! A session from inside: round by round, agent by agent and tool by tool, how many worked at once, and who the end
//! waited for.

use crate::money::{Cost, Prices, Spent, Tokens};
use crate::path::{Lane, path};
use crate::session::{Agent, MAIN, Session};
use crate::summary::Summary;
use crate::track::Launch;
use crate::when::Moment;
use lab_trace::{Span, covered, union, without};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

/// Whoever launches an agent to work behind has an answer before this many milliseconds, if nothing else has to end first.
const AT_ONCE: u64 = 1000;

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
    /// For how long. Nothing if no line says what it answered to.
    pub working_ms: Option<u64>,
    /// Its requests to the model.
    pub requests: u64,
    /// Their tokens.
    pub tokens: Tokens,
    /// What they cost.
    #[serde(flatten)]
    pub cost: Cost,
    /// How many times it used a tool.
    pub tools: usize,
    /// For how long the end waited for it. Nothing if nobody knows when it worked, or when the main one did.
    pub path_ms: Option<u64>,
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
    /// The most that there were. Nothing if nobody knows when they worked.
    pub most: Option<usize>,
    /// For how long there were exactly so many. It adds up to `elapsed_ms`, and without that there is none.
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
        let known = session.timed();
        let pieces = if known { path(&lanes(session)) } else { Vec::new() };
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
            by_agent: session
                .agents
                .iter()
                .zip(waited)
                .map(|(agent, waited)| doer(agent, known.then_some(waited), prices))
                .collect(),
            by_tool: tools(session),
            at_once: at_once(session),
            path: pieces.iter().map(step).collect(),
        }
    }
}

fn rounds(session: &Session, prices: &Prices) -> Vec<Round> {
    if !session.timed() {
        return Vec::new();
    }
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
            // Nobody knows of which one is what cannot be read.
            cost: prices.cost(&spent).of_all(session.unread() == 0),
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

fn doer(agent: &Agent, path_ms: Option<u64>, prices: &Prices) -> Doer {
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
        working_ms: agent.timed().then(|| covered(agent.track.spans.clone())),
        requests: spent.requests(),
        tokens: spent.tokens(),
        cost: prices.cost(&spent).of_all(!agent.unread),
        tools: agent.calls(),
        path_ms: path_ms.filter(|_| agent.timed()),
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
    if !session.timed() {
        return AtOnce::default();
    }
    let Some((begin, end)) = session.bounds.filter(|_| session.worked()) else {
        return AtOnce { most: Some(0), ms: BTreeMap::new() };
    };
    let spans: Vec<Span> = session.agents.iter().flat_map(|agent| agent.track.spans.iter().copied()).collect();
    let mut ms = lab_trace::at_once(&spans);
    let most = ms.last_key_value().map_or(0, |(most, _)| *most);
    // When nobody worked, which is what is left.
    let nobody = (end - begin).saturating_sub(session.working());
    if nobody > 0 {
        ms.insert(0, nobody);
    }
    AtOnce { most: Some(most), ms }
}

/// Who launched whom, and when each one worked and waited.
fn lanes(session: &Session) -> Vec<Lane> {
    let places: HashMap<&str, usize> =
        session.agents.iter().enumerate().map(|(place, agent)| (agent.id.as_str(), place)).collect();
    let calls: HashMap<&str, &Agent> =
        session.agents.iter().filter_map(|agent| Some((agent.call.as_deref()?, agent))).collect();
    // Whether the agent works behind whoever launched it. If nobody says it, a tool that answers when its agent has ended is
    // waited for. If the agent goes on, it works behind, and then the answer came at once, or together with that of another
    // tool. One that was waited for and then went on behind was answered later, and alone. The last line of the agent can come
    // a bit after the answer, so it has to go on for longer than somebody waited.
    let behind = |launch: &&Launch| {
        let agent = calls.get(launch.call.as_str());
        let ends = agent.and_then(|agent| agent.track.spans.first()).map(|span| span.1);
        let guess = |(ends, answered): (u64, u64)| {
            let waited = answered.saturating_sub(launch.begin);
            (launch.along || waited <= AT_ONCE) && ends.saturating_sub(answered) > waited
        };
        launch.behind.unwrap_or_else(|| ends.zip(launch.end).is_some_and(guess))
    };
    let lane = |agent: &Agent| {
        let waited = agent.track.launches.iter().filter(|launch| !behind(launch));
        let waited = union(waited.map(|launch| (launch.begin, launch.end.unwrap_or(u64::MAX))).collect());
        // What is in both.
        let waits = without(&agent.track.held, &without(&agent.track.held, &waited));
        let parent = agent.parent.as_deref().and_then(|parent| places.get(parent)).copied();
        Lane { parent, spans: agent.track.spans.clone(), waits }
    };
    session.agents.iter().map(lane).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_between_two_moments_counts() {
        let spans = [(0, 10), (20, 30), (40, 50)];
        assert_eq!(within(&spans, (5, 45)), 5 + 10 + 5);
        assert_eq!(within(&spans, (22, 24)), 2);
        assert_eq!((within(&spans, (10, 20)), within(&spans, (50, 60)), within(&spans, (30, 30))), (0, 0, 0));
    }
}
