//! A session from the inside: agent by agent, and tool by tool.

use super::prices::{Bill, Prices};
use super::stretch::{Clock, ends, first_known, long};
use crate::answer::{AgentRow, ToolRow};
use crate::facts::{Agent, Call, Session, Span, union};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};

/// The main one, and then the others by when they started. Those of which nobody knows it are the last.
pub(super) fn by_agent(session: &Session, clock: &Clock, prices: &Prices) -> Vec<AgentRow> {
    let agents = session.agents.iter().zip(&clock.stretches);
    let mut rows: Vec<_> = agents.map(|(agent, stretches)| of_agent(agent, stretches, prices)).collect();
    if let Some(others) = rows.get_mut(1..) {
        others.sort_by_key(|row| (row.started.is_none(), row.started));
    }
    rows
}

fn of_agent(agent: &Agent, stretches: &[Span], prices: &Prices) -> AgentRow {
    let (mut bill, mut seen, mut models) = (Bill::default(), HashSet::new(), Vec::new());
    for request in &agent.requests {
        bill.add(request);
        if seen.insert(&*request.model) {
            models.push(request.model.to_string());
        }
    }
    let (started, ended) = ends(stretches.iter(), || first_known([agent]));
    AgentRow {
        agent: agent.called().to_owned(),
        name: agent.name.clone(),
        kind: agent.of_type().map(str::to_owned),
        parent: agent.parent.called().map(str::to_owned),
        effort: agent.effort.clone(),
        models,
        started,
        ended,
        spans: stretches.to_vec(),
        working_ms: long(&union(stretches.to_vec())),
        requests: bill.requests(),
        tokens: bill.tokens(),
        cost: bill.cost(prices),
        tools: agent.calls.len() as i64,
    }
}

/// The ones with more time first, then with more calls, and then by name.
pub(super) fn by_tool(session: &Session) -> Vec<ToolRow> {
    let mut tools: BTreeMap<&str, Vec<&Call>> = BTreeMap::new();
    for call in session.agents.iter().flat_map(|agent| &agent.calls) {
        tools.entry(&call.tool).or_default().push(call);
    }
    let mut rows: Vec<_> = tools.into_iter().map(|(tool, calls)| of_tool(tool, &calls)).collect();
    rows.sort_by_key(|row| (Reverse(row.total_ms), Reverse(row.calls)));
    rows
}

fn of_tool(tool: &str, calls: &[&Call]) -> ToolRow {
    let spans: Vec<Span> = calls.iter().filter_map(|call| call.span()).collect();
    ToolRow {
        tool: tool.to_owned(),
        calls: calls.len() as i64,
        failed: calls.iter().filter(|call| call.failed).count() as i64,
        unfinished: (calls.len() - spans.len()) as i64,
        // Calls at the same time count each one, and a file can say that thousands of them took centuries.
        total_ms: spans.iter().fold(0, |sum, span| sum.saturating_add(span.ms())),
        longest_ms: spans.iter().map(|span| span.ms()).max().unwrap_or(0),
        busy_ms: long(&union(spans)),
    }
}
