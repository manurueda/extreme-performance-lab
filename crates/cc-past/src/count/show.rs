//! A session from the inside: round by round, agent by agent and tool by tool.

use super::path::path;
use super::session::{Agent, Session};
use super::time::{at_once, date, inside, length, total, union};
use super::used::Used;
use crate::answer::{self, Piece, Round, Show, Tool};
use crate::prices::Prices;
use crate::read::transcript::{Call, Span};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};

impl Session {
    /// From the inside.
    pub fn show(&self, prices: &Prices) -> Show {
        let calls = self.calls();
        let agents = self.agents.iter().zip(&calls);
        let each: Vec<Vec<Span>> = self.agents.iter().map(|agent| union(agent.spans.iter().copied())).collect();
        let piece = |part: super::path::Part| Piece {
            agent: self.agents[part.agent].id.clone(),
            started: date(part.span.from),
            ms: length(part.span),
        };
        Show {
            summary: self.summary(prices),
            by_round: self.rounds(prices),
            by_agent: agents.map(|(agent, calls)| agent.show(calls.len(), prices)).collect(),
            by_tool: tools(calls.iter().flatten()),
            at_once: at_once(each.iter().map(Vec::as_slice), self.whole),
            path: path(&self.agents).into_iter().map(piece).collect(),
        }
    }

    /// The calls of each agent. What two of them have belongs to the first one, like a request, and ended as the first
    /// copy with a result says.
    fn calls(&self) -> Vec<Vec<Call>> {
        let mut ended = HashMap::new();
        for call in self.agents.iter().flat_map(|agent| &agent.calls).filter(|call| call.to.is_some()) {
            ended.entry(call.key).or_insert((call.to, call.failed));
        }
        let mut seen = HashSet::new();
        let mut first = |call: &Call| {
            let (to, failed) = ended.get(&call.key).copied().unwrap_or_default();
            seen.insert(call.key).then(|| Call { to, failed, ..call.clone() })
        };
        self.agents.iter().map(|agent| agent.calls.iter().filter_map(&mut first).collect()).collect()
    }

    /// One for each message of the person. They are in the order of the clock, so none of them overlaps another one.
    fn rounds(&self, prices: &Prices) -> Vec<Round> {
        let mut used: Vec<Used> = self.people.iter().map(|_| Used::default()).collect();
        for request in self.agents.iter().flat_map(|agent| &agent.requests) {
            // What was asked before the person wrote for the first time is of no round.
            let begun = self.people.partition_point(|at| *at <= request.at);
            if let Some(round) = begun.checked_sub(1) {
                used[round].add(request);
            }
        }
        let round = |(nth, used): (usize, &Used)| {
            let from = self.people[nth];
            let to = self.people.get(nth + 1).copied().unwrap_or(self.whole.to.max(from));
            Round {
                n: nth as u64 + 1,
                started: date(from),
                ended: date(to),
                working_ms: inside(&self.worked, Span { from, to }),
                requests: used.requests,
                money: used.money(prices),
            }
        };
        used.iter().enumerate().map(round).collect()
    }
}

impl Agent {
    fn show(&self, tools: usize, prices: &Prices) -> answer::Agent {
        let used = Used::of(&self.requests);
        let mut models: Vec<String> = Vec::new();
        for model in self.requests.iter().filter_map(|request| request.model.as_deref()) {
            if !models.iter().any(|one| one == model) {
                models.push(model.to_owned());
            }
        }
        answer::Agent {
            agent: self.id.clone(),
            name: self.name.clone(),
            kind: self.kind.clone(),
            parent: self.parent.clone(),
            effort: self.effort.clone(),
            models,
            started: self.spans.first().map(|span| date(span.from)),
            ended: self.spans.iter().map(|span| span.to).max().map(date),
            stretches: self.spans.len() as u64,
            working_ms: total(&self.spans),
            requests: used.requests,
            tokens: used.tokens,
            money: used.money(prices),
            tools: tools as u64,
            spans: self
                .spans
                .iter()
                .map(|span| answer::Span { started: date(span.from), ended: date(span.to) })
                .collect(),
        }
    }
}

/// All the calls of each tool, from the one that took the most time.
fn tools<'a>(calls: impl Iterator<Item = &'a Call>) -> Vec<Tool> {
    let mut all: BTreeMap<&str, Tool> = BTreeMap::new();
    for call in calls {
        let tool = all.entry(&call.tool).or_insert_with(|| Tool {
            tool: call.tool.as_ref().to_owned(),
            calls: 0,
            failed: 0,
            unfinished: 0,
            total_ms: 0,
            longest_ms: 0,
        });
        tool.calls += 1;
        tool.failed += u64::from(call.failed);
        match call.to {
            Some(to) => {
                let took = length(Span { from: call.from, to });
                tool.total_ms += took;
                tool.longest_ms = tool.longest_ms.max(took);
            }
            None => tool.unfinished += 1,
        }
    }
    let mut all: Vec<Tool> = all.into_values().collect();
    all.sort_by_key(|tool| Reverse(tool.total_ms));
    all
}
