//! What `show` says: a session from the inside.

use super::list::said;
use crate::json::{ByAgent, ByRound, PathPiece, Shown, Utc};
use crate::model::{Request, Session};
use crate::money::{Prices, once};
use crate::time::{Span, at_once, background, path, times, tools};

/// A session from the inside. Nothing, if nobody said or did anything in it.
pub fn show(session: &Session, prices: &Prices) -> Option<Shown> {
    let times = times(session)?;
    let requests = once(session);
    // Each request is of one agent, and of one round if the person had already written something.
    let mut of_agent: Vec<Vec<&Request>> = vec![Vec::new(); session.agents.len()];
    let mut of_round: Vec<Vec<&Request>> = vec![Vec::new(); times.rounds.len()];
    for (agent, request) in &requests {
        of_agent[*agent].push(request);
        // The file of the main agent says which message each of its requests comes after. For the others, only the clock can.
        let round = if *agent == 0 { request.round.checked_sub(1) } else { times.round_at(request.at) };
        if let Some(round) = round.and_then(|round| of_round.get_mut(round)) {
            round.push(request);
        }
    }

    let rounds = times.rounds.iter().zip(of_round).enumerate();
    let by_round = rounds.map(|(at, ((started, ended), requests))| {
        let working_ms = times.work.between(*started, *ended);
        // Before the first work and after the last one nobody waits: that is not the session any more.
        let inside = (*ended).min(times.whole.1).saturating_sub((*started).max(times.whole.0));
        ByRound {
            n: at + 1,
            started: Utc(*started),
            ended: Utc(*ended),
            working_ms,
            waiting_ms: inside.saturating_sub(working_ms),
            requests: requests.len(),
            cost: prices.cost(requests),
        }
    });

    let pieces = path(session, &times);
    let mut path_ms = vec![0; session.agents.len()];
    for piece in &pieces {
        path_ms[piece.agent] += piece.span.1 - piece.span.0;
    }
    let by_agent = session.agents.iter().zip(of_agent).enumerate().map(|(at, (agent, requests))| {
        // One does not overlap with the next one, and they come in order.
        let spans: Vec<Span> = times.stretches[at].iter().map(|one| one.span).collect();
        let mut models: Vec<String> = Vec::new();
        for request in &requests {
            if !models.iter().any(|one| **one == *request.model) {
                models.push(request.model.to_string());
            }
        }
        let mut one = ByAgent {
            agent: agent.id.clone(),
            number: at,
            name: agent.name.clone(),
            kind: agent.kind.clone(),
            parent: agent.parent.clone(),
            background: background(session, &times, at),
            effort: agent.effort.clone(),
            models,
            started: spans.first().map(|span| Utc(span.0)),
            ended: spans.last().map(|span| Utc(span.1)),
            stretches: spans.len(),
            working_ms: spans.iter().map(|span| span.1 - span.0).sum(),
            path_ms: path_ms[at],
            requests: requests.len(),
            tokens: requests.iter().filter_map(|request| request.tokens).sum(),
            cost: prices.cost(requests),
            unread: agent.unread,
            tools: agent.calls.len(),
            spans,
        };
        if one.unread {
            // It may have asked for more, and what that cost nobody knows.
            one.cost.cost_usd = None;
        }
        one
    });

    Some(Shown {
        by_round: by_round.collect(),
        by_agent: by_agent.collect(),
        by_tool: tools(session),
        at_once: at_once(&times),
        path: pieces
            .iter()
            .map(|piece| PathPiece {
                agent: session.agents[piece.agent].id.clone(),
                started: Utc(piece.span.0),
                ms: piece.span.1 - piece.span.0,
            })
            .collect(),
        whole: said(session, &times, &requests, prices),
    })
}
