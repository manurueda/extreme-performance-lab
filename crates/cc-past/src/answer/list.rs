//! What `list` says: a line for each session, and all of them together.

use super::Asked;
use super::some::{some, together};
use crate::json::{Cost, Listed, Utc};
use crate::model::{Ms, Session, Unread};
use crate::money::{Prices, once};
use crate::read::Past;
use crate::time::{Work, at_once, times};

/// What `list` says.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Listing {
    /// The newest one first.
    pub sessions: Vec<Listed>,
    /// How many more are older than those, and were left out by the limit.
    pub older: usize,
    /// How many there are in the folder, whatever somebody wants.
    pub there: usize,
    /// When at least one of these sessions worked in that period: what overlaps, and what one copied from another, is there
    /// once.
    pub working_ms: Ms,
    /// What they cost together in that period, with each request once. It is what `cost` says of all of them.
    pub cost: Cost,
    /// What cannot be read of these sessions, and of those that nobody can tell what they are.
    pub unread: Vec<Unread>,
}

/// The sessions, the newest one first.
pub fn list(past: &Past, asked: &Asked, prices: &Prices) -> Listing {
    let (all, older, unread) = some(past, asked, prices);
    let work = Work::of(all.iter().flat_map(|one| one.spans.iter().copied()).collect());
    let cost = prices.cost(together(&all, &asked.period).into_iter().map(|(_, _, request)| request));
    let sessions = all.into_iter().map(|one| one.listed).collect();
    Listing { sessions, older, there: past.sessions().len(), working_ms: asked.period.worked(&work), cost, unread }
}

/// A session, as a list says it. Nothing, if nobody said or did anything in it.
pub fn listed(session: &Session, prices: &Prices) -> Option<Listed> {
    let times = times(session)?;
    let requests = once(session);
    let (started, ended) = times.whole;
    let (elapsed_ms, working_ms) = (ended - started, times.work.total());
    Some(Listed {
        session: session.id.clone(),
        project: session.project.clone(),
        started: Utc(started),
        ended: Utc(ended),
        elapsed_ms,
        working_ms,
        waiting_ms: elapsed_ms - working_ms,
        rounds: times.rounds.len(),
        agents: session.agents.len().saturating_sub(1),
        most_at_once: at_once(&times).most,
        requests: requests.len(),
        tokens: requests.iter().map(|(_, request)| request.tokens).sum(),
        cost: prices.cost(requests.iter().map(|(_, request)| *request)),
        broken_lines: session.broken,
        unread: session.unread.clone(),
    })
}
